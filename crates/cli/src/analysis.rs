//! Reads the arguments of `verify errors` and `verify report` and asks for the analysis.

use std::path::PathBuf;

use clap::ArgMatches;
use verify_collector::{Analysis, analyze, pacman_log, parse_time};
use verify_core::pacman::History;

use crate::{Failure, Result, at_store, now, open};
use verify_words::Lang;

pub fn run(lang: Lang, args: &ArgMatches) -> Result<Analysis> {
    let since = args.get_one::<String>("since");
    let since = since.map(|text| parse_since(lang, text)).transpose()?;
    let history = read_log(args)?;
    let since = match since {
        Some(time) => time,
        None => last_change(lang, &history)?,
    };
    let (mut store, redactor) = open(lang)?;
    analyze(&mut store, &redactor, history, since, now()).map_err(|error| at_store(lang, error))
}

pub fn read_log(args: &ArgMatches) -> Result<History> {
    let path = args.get_one::<PathBuf>("log").expect("has a default");
    pacman_log::read(path).map_err(|error| Failure::Data(path.display().to_string(), error))
}

fn parse_since(lang: Lang, text: &str) -> Result<i64> {
    parse_time(text).ok_or_else(|| {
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
        .and_then(|change| parse_time(&change.started_at))
        .ok_or_else(|| {
            let message = lang.pick(
                "The pacman log shows no change. Use --since.",
                "O log do pacman não mostra nenhuma mudança. Use --since.",
            );
            Failure::Message(message.to_owned())
        })
}
