//! One collection: reads what appeared since the last one and keeps it grouped.

use verify_core::errors::{ErrorKey, Origin, RETENTION, Source};
use verify_core::failures::MODULE_LOADER;
use verify_core::redact::Redactor;
use verify_core::timeline::{Boot, Clock};

use crate::store::Store;
use crate::{Result, boots, journal, packages, units};

/// Entries per collection. What is past this is left for the next one.
const MAX_ENTRIES: u64 = 200_000;

pub struct Collected {
    pub entries: u64,
    pub unknown_lines: u64,
    pub limited: bool,
    pub stopped_early: bool,
    /// Starts of the computer with a clock that was wrong, or that may have been.
    pub wrong_clocks: u64,
    /// Every start of the computer that is known, oldest first.
    pub boots: Vec<Boot>,
    /// The ones the journal still has, with none missing between them. They may be older than the
    /// time limit: the computer can stay on for months.
    pub recent_boots: Vec<Boot>,
}

pub fn collect(store: &mut Store, redactor: &Redactor, now: i64) -> Result<Collected> {
    let oldest_allowed = now - RETENTION;
    let mut listed = boots::list()?;
    let oldest = boots::place(store, &mut listed, now)?;
    let wrong_clocks = listed.iter().filter(|boot| boot.clock != Clock::Right);
    let wrong_clocks = wrong_clocks.count();
    let (seen, unread) = boots::look(store, &listed, now)?;
    let mut writer = store.begin()?;
    let cursor = writer.get("cursor")?;
    let last: Option<i64> = writer.get("last_collection")?.and_then(|v| v.parse().ok());
    let started: Option<i64> = writer.get("history_start")?.and_then(|v| v.parse().ok());

    let start = match (started, last, oldest) {
        // The journal erased entries that had not been read yet: there is a hole in the history.
        (Some(_), Some(last), Some(oldest)) if last < oldest => oldest,
        (Some(started), _, _) => started,
        (None, _, oldest) => oldest.unwrap_or(now),
    };

    let (mut entries, mut last_cursor) = (0, None);
    let outcome = journal::read(cursor.as_deref(), oldest_allowed, MAX_ENTRIES, |entry| {
        let (source, text) = match &entry.message {
            Some(message) => (Source::Message, redactor.message(message)),
            None => (Source::Unreadable, String::new()),
        };
        let key = ErrorKey {
            source,
            program: redactor.name(&entry.program),
            unit: redactor.name(&entry.unit),
            text,
        };
        // A path in the home folder is personal and belongs to no package.
        let program = packages::path(&entry.failed_program);
        let origin = Origin {
            program: program.map_or_else(String::new, |path| redactor.path(&path)),
            unit: redactor.name(&entry.failed_unit),
        };
        entries += 1;
        last_cursor = Some(entry.cursor);
        // A wrong clock must not create errors in the future, which would never expire.
        let time = entry.time.min(now);
        writer.add(&key, &origin, time, time)
    })?;

    let (failed, skipped) = units::failed()?;
    for unit in failed {
        let loader = unit.name == MODULE_LOADER;
        let origin = Origin {
            program: String::new(),
            unit: String::from(if loader && unit.of_system {
                MODULE_LOADER
            } else {
                ""
            }),
        };
        // Otherwise the one of a person would mix with the one of the system.
        let of_person = loader && !unit.of_system;
        let key = ErrorKey {
            source: match of_person {
                true => Source::FailedUserUnit,
                false => Source::FailedUnit,
            },
            program: String::new(),
            unit: redactor.name(&unit.name),
            text: String::new(),
        };
        let first = unit.since.unwrap_or(now).min(now);
        writer.add(&key, &origin, first, now)?;
    }

    let boots = boots::save(&writer, seen, &listed, now)?;
    let recent_boots = boots::recent(&writer, &listed, oldest_allowed)?;
    if let Some(cursor) = last_cursor {
        writer.set("cursor", &cursor)?;
    }
    writer.set("history_start", &start.max(oldest_allowed).to_string())?;
    writer.set("last_collection", &now.to_string())?;
    writer.set("limited", if outcome.limited { "1" } else { "0" })?;
    writer.finish(now)?;
    Ok(Collected {
        entries,
        unknown_lines: outcome.unknown_lines + skipped + unread,
        limited: outcome.limited,
        stopped_early: outcome.stopped_early,
        wrong_clocks: wrong_clocks as u64,
        boots,
        recent_boots,
    })
}
