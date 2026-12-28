//! One collection: reads what appeared since the last one and keeps it grouped.

use verify_core::errors::{ErrorKey, Origin, RETENTION, Source};
use verify_core::redact::Redactor;

use crate::store::Store;
use crate::{Result, journal, packages, units};

/// Entries per collection. What is past this is left for the next one.
const MAX_ENTRIES: u64 = 200_000;

pub struct Collected {
    pub entries: u64,
    pub unknown_lines: u64,
    pub limited: bool,
    pub stopped_early: bool,
    /// When each boot the journal still keeps started.
    pub boots: Vec<i64>,
}

pub fn collect(store: &mut Store, redactor: &Redactor, now: i64) -> Result<Collected> {
    let oldest_allowed = now - RETENTION;
    let mut writer = store.begin()?;
    let cursor = writer.get("cursor")?;
    let last: Option<i64> = writer.get("last_collection")?.and_then(|v| v.parse().ok());
    let started: Option<i64> = writer.get("history_start")?.and_then(|v| v.parse().ok());

    let boots = journal::boots()?;
    let oldest = boots.iter().copied().min();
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
        let key = ErrorKey {
            source: Source::FailedUnit,
            program: String::new(),
            unit: redactor.name(&unit.name),
            text: String::new(),
        };
        let first = unit.since.unwrap_or(now).min(now);
        writer.add(&key, &Origin::default(), first, now)?;
    }

    if let Some(cursor) = last_cursor {
        writer.set("cursor", &cursor)?;
    }
    writer.set("history_start", &start.max(oldest_allowed).to_string())?;
    writer.set("last_collection", &now.to_string())?;
    writer.set("limited", if outcome.limited { "1" } else { "0" })?;
    writer.finish(now)?;
    Ok(Collected {
        entries,
        unknown_lines: outcome.unknown_lines + skipped,
        limited: outcome.limited,
        stopped_early: outcome.stopped_early,
        boots,
    })
}
