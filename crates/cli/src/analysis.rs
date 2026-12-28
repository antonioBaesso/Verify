//! What `verify errors` and `verify report` show: the new errors and the suspects of each one.

use std::path::PathBuf;

use clap::ArgMatches;
use verify_collector::{Collected, Error, pacman_log};
use verify_core::errors::{Comparison, compare};
use verify_core::pacman::{History, Transaction};
use verify_core::suspects::{Changes, Suspects, suspects};

use crate::lang::Lang;
use crate::{Failure, Result, at_store, collect, errors};

pub struct Analysis {
    /// Since when errors count as new.
    pub since: i64,
    /// Transactions with packages from that moment on.
    pub transactions: Vec<Transaction>,
    pub errors: Comparison,
    /// One for each new error, in the same order. Or why it was not possible to look for them.
    pub suspects: std::result::Result<Vec<Suspects>, Error>,
    /// Answers of systemd and pacman that made no sense while looking for suspects.
    pub unread: u64,
    pub collected: Collected,
    /// Errors not kept so far, for being over the limits.
    pub dropped: u64,
    /// Lines of the pacman log that were not recognized. The change could be one of them.
    pub unknown_lines: usize,
}

pub fn run(lang: Lang, args: &ArgMatches) -> Result<Analysis> {
    let since = args.get_one::<String>("since");
    let since = since.map(|text| parse_since(lang, text)).transpose()?;
    let history = read_log(args)?;
    let since = match since {
        Some(time) => time,
        None => last_change(lang, &history)?,
    };

    let (store, collected) = collect(lang)?;
    let summary = store.summary().map_err(|error| at_store(lang, error))?;
    let groups = store.groups().map_err(|error| at_store(lang, error))?;
    let errors = compare(groups, since, summary.history_start.unwrap_or(since));

    let mut unknown_lines = history.unknown_lines;
    let mut times = Vec::new();
    let mut transactions = Vec::new();
    for item in history.transactions {
        match errors::parse_time(&item.started_at) {
            _ if item.changes.is_empty() => {}
            Some(time) => {
                times.push(time);
                transactions.push(item);
            }
            None => unknown_lines += 1,
        }
    }
    let changes: Vec<_> = times
        .iter()
        .zip(&transactions)
        .map(|(time, transaction)| Changes {
            time: *time,
            transaction,
        })
        .collect();

    let boots = &collected.boots;
    let mut unread = 0;
    // Without suspects, the errors are still worth showing.
    let suspects = verify_collector::origins(&errors.new, boots).map(|origins| {
        unread = origins.unread;
        let both = origins.failed.iter().zip(&errors.new);
        both.map(|(failed, group)| suspects(failed, group.first_seen, since, &changes, boots))
            .collect()
    });
    let mut times = times.into_iter();
    transactions.retain(|_| times.next().is_some_and(|time| time >= since));

    Ok(Analysis {
        since,
        suspects,
        unread,
        transactions,
        errors,
        collected,
        dropped: summary.dropped,
        unknown_lines,
    })
}

pub fn read_log(args: &ArgMatches) -> Result<History> {
    let path = args.get_one::<PathBuf>("log").expect("has a default");
    pacman_log::read(path).map_err(|error| Failure::Data(path.display().to_string(), error))
}

fn parse_since(lang: Lang, text: &str) -> Result<i64> {
    errors::parse_time(text).ok_or_else(|| {
        let message = lang.pick(
            "Invalid date. Use \"2026-12-27\" or \"2026-12-27 10:30\".",
            "Data inválida. Use \"2026-12-27\" ou \"2026-12-27 10:30\".",
        );
        Failure::Message(message.to_owned())
    })
}

fn last_change(lang: Lang, history: &History) -> Result<i64> {
    let change = history.last_change();
    change
        .and_then(|change| errors::parse_time(&change.started_at))
        .ok_or_else(|| {
            let message = lang.pick(
                "The pacman log shows no change. Use --since.",
                "O log do pacman não mostra nenhuma mudança. Use --since.",
            );
            Failure::Message(message.to_owned())
        })
}
