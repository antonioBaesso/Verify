//! Crosses the package changes with the errors. The terminal and the interface show the same one.

use verify_core::errors::{Comparison, compare};
use verify_core::pacman::{History, Transaction};
use verify_core::redact::Redactor;
use verify_core::suspects::{Changes, Suspects, suspects};
use verify_core::timeline::starts_for;

use crate::pacman_log::parse_time;
use crate::{Collected, Result, Store, collect, origins};

pub struct Analysis {
    /// Since when errors count as new.
    pub since: i64,
    /// Transactions with packages from that moment on, and when each one started.
    pub transactions: Vec<(i64, Transaction)>,
    pub errors: Comparison,
    /// One for each new error, in the same order. Or why it was not possible to look for them.
    pub suspects: Result<Vec<Suspects>>,
    /// Answers of systemd and pacman that made no sense while looking for suspects.
    pub unread: u64,
    pub collected: Collected,
    /// Since when there is data about errors.
    pub history_start: i64,
    /// Errors not kept so far, for being over the limits.
    pub dropped: u64,
    /// Lines of the pacman log that were not recognized. The change could be one of them.
    pub unknown_lines: usize,
    /// The last change is dated after now, so errors that came after it count as old.
    pub clock_was_ahead: bool,
}

/// Collects what is new and compares it with what existed before `since`.
pub fn analyze(
    store: &mut Store,
    redactor: &Redactor,
    history: History,
    since: i64,
    now: i64,
) -> Result<Analysis> {
    // A log from when the clock was ahead cannot be from the future.
    let clock_was_ahead = since > now;
    let since = since.min(now);
    let collected = collect(store, redactor, now)?;
    let summary = store.summary()?;
    let history_start = summary.history_start.unwrap_or(since);
    let errors = compare(store.groups()?, since, history_start);

    let mut unknown_lines = history.unknown_lines;
    let mut transactions = Vec::new();
    for item in history.transactions {
        match parse_time(&item.started_at) {
            _ if item.changes.is_empty() => {}
            Some(time) => transactions.push((time.min(now), item)),
            None => unknown_lines += 1,
        }
    }
    let changes: Vec<_> = transactions
        .iter()
        .map(|(time, transaction)| Changes {
            time: *time,
            transaction,
        })
        .collect();

    // Before a hole in the history, a boot may be missing from the list.
    let kept = collected.boots.iter();
    let kept = kept.filter(|boot| boot.start >= history_start);
    let boots: Vec<_> = kept.chain(&collected.recent_boots).cloned().collect();
    let mut starts: Vec<_> = boots.iter().map(|boot| boot.start).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut unread = 0;
    // Without suspects, the errors are still worth showing.
    let suspects = origins(&errors.new, &starts, now).map(|origins| {
        unread = origins.unread;
        let both = origins.failed.iter().zip(&errors.new);
        both.map(|(failed, group)| {
            let boots = starts_for(group.first_seen, now, &boots);
            suspects(failed, group.first_seen, since, &changes, boots)
        })
        .collect()
    });
    transactions.retain(|(time, _)| *time >= since);

    Ok(Analysis {
        since,
        transactions,
        errors,
        suspects,
        unread,
        collected,
        history_start,
        dropped: summary.dropped,
        unknown_lines,
        clock_was_ahead,
    })
}
