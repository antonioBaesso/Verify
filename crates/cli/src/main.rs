mod analysis;
mod args;
mod errors;
mod history;
mod report;

use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::ArgMatches;
use verify_collector::{Error, Store};
use verify_core::redact::Redactor;

use verify_words::Lang;
use verify_words::errors::{collection_warnings, explain};

type Result<T> = std::result::Result<T, Failure>;

/// What stopped the program.
enum Failure {
    /// Reading or keeping data failed, at this place.
    Data(String, Error),
    Output(io::Error),
    /// A message ready to show.
    Message(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Output(error)
    }
}

fn main() -> ExitCode {
    let lang = Lang::from_env();
    let matches = args::command(lang).get_matches();
    let message = match run(lang, &matches) {
        Ok(()) => return ExitCode::SUCCESS,
        // Whoever read the output closed it first, as in `verify history | head`.
        Err(Failure::Output(error)) if error.kind() == io::ErrorKind::BrokenPipe => {
            return ExitCode::SUCCESS;
        }
        Err(Failure::Output(error)) => format!(
            "{}: {error}",
            lang.pick(
                "Could not write the output",
                "Não consegui escrever a saída"
            )
        ),
        Err(Failure::Data(place, error)) => format!("{place}: {}", explain(lang, &error)),
        Err(Failure::Message(message)) => message,
    };
    eprintln!("{message}");
    ExitCode::FAILURE
}

fn run(lang: Lang, matches: &ArgMatches) -> Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    match matches.subcommand() {
        Some(("history", args)) => {
            let limit = args
                .get_one::<usize>("limit")
                .copied()
                .filter(|_| !args.get_flag("all"));
            history::print(
                &mut out,
                lang,
                &analysis::read_log(args)?,
                limit,
                args.get_flag("details"),
            )?;
        }
        Some(("errors", args)) => {
            let analysis = analysis::run(lang, args)?;
            errors::print(&mut out, lang, &analysis, args.get_flag("all"))?;
        }
        Some(("report", args)) => {
            let analysis = analysis::run(lang, args)?;
            let hide = verify_collector::hide()
                .map_err(|error| Failure::Data("getent".to_owned(), error))?;
            let text = verify_words::report::build(lang, &analysis, &hide);
            // What is shown here is exactly what is copied.
            write!(out, "{text}")?;
            out.flush()?;
            report::print_notice(lang);
            if args.get_flag("copy") {
                report::confirm_and_copy(lang, &text)?;
            }
        }
        Some(("collect", _)) => {
            let (mut store, redactor) = open(lang)?;
            let collected = verify_collector::collect(&mut store, &redactor, now())
                .map_err(|error| at_store(lang, error))?;
            let summary = store.summary().map_err(|error| at_store(lang, error))?;
            writeln!(
                out,
                "{}: {}",
                lang.pick("Errors read", "Erros lidos"),
                collected.entries
            )?;
            for warning in collection_warnings(lang, &collected, summary.dropped) {
                writeln!(out, "{warning}")?;
            }
        }
        Some(("data", args)) => {
            let path = store_path(lang)?;
            if args.get_flag("delete") {
                let deleted = Store::delete(&path).map_err(|error| at_store(lang, error.into()))?;
                if deleted {
                    writeln!(out, "{}", lang.pick(
                        "History deleted. The window follows the theme of the system again. The next collection imports again what the journal still has.\nIf you turned the timer on, turn it off: systemctl --user disable --now verify-collect.timer",
                        "Histórico apagado. A janela volta a seguir o tema do sistema. A próxima coleta importa de novo o que o journal ainda tiver.\nSe você ligou o timer, desligue: systemctl --user disable --now verify-collect.timer",
                    ))?;
                } else {
                    writeln!(
                        out,
                        "{}",
                        lang.pick(
                            "There was nothing to delete.",
                            "Não havia nada para apagar."
                        )
                    )?;
                }
            } else {
                // Looking must not create the file.
                let summary = if path.exists() {
                    Some(
                        Store::open(&path, now())
                            .and_then(|s| s.summary())
                            .map_err(|e| at_store(lang, e))?,
                    )
                } else {
                    None
                };
                errors::print_data(&mut out, lang, &path, summary.as_ref())?;
            }
        }
        _ => unreachable!("clap requires a known subcommand"),
    }
    Ok(out.flush()?)
}

fn now() -> i64 {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    i64::try_from(time).unwrap_or(i64::MAX)
}

fn open(lang: Lang) -> Result<(Store, Redactor)> {
    let place = |error| at_store(lang, error);
    // First of all: without knowing whose name to hide, nothing is kept.
    let redactor = verify_collector::redactor().map_err(place)?;
    let store = Store::open(&store_path(lang)?, now()).map_err(place)?;
    Ok((store, redactor))
}

fn store_path(lang: Lang) -> Result<PathBuf> {
    verify_collector::default_path().ok_or_else(|| {
        Failure::Message(
            lang.pick(
                "Could not find your home folder.",
                "Não encontrei a sua pasta pessoal.",
            )
            .to_owned(),
        )
    })
}

fn at_store(lang: Lang, error: Error) -> Failure {
    Failure::Data(
        lang.pick(
            "Could not update the history",
            "Não consegui atualizar o histórico",
        )
        .to_owned(),
        error,
    )
}
