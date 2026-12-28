mod analysis;
mod args;
mod errors;
mod history;
mod lang;
mod report;
mod suspects;

use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::ArgMatches;
use verify_collector::{Collected, Error, Store};

use crate::lang::Lang;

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
            let hidden = |redactor: verify_collector::Result<_>| {
                redactor.map_err(|error| Failure::Data("getent".to_owned(), error))
            };
            let hide = report::Hide {
                texts: hidden(verify_collector::redactor())?,
                packages: hidden(verify_collector::package_redactor())?,
            };
            let text = report::build(lang, &analysis, &hide);
            // What is shown here is exactly what is copied.
            write!(out, "{text}")?;
            out.flush()?;
            report::print_notice(lang);
            if args.get_flag("copy") {
                report::confirm_and_copy(lang, &text)?;
            }
        }
        Some(("collect", _)) => {
            let (store, collected) = collect(lang)?;
            let summary = store.summary().map_err(|error| at_store(lang, error))?;
            writeln!(
                out,
                "{}: {}",
                lang.pick("Errors read", "Erros lidos"),
                collected.entries
            )?;
            for warning in errors::collection_warnings(lang, &collected, summary.dropped) {
                writeln!(out, "{warning}")?;
            }
        }
        Some(("data", args)) => {
            let path = store_path(lang)?;
            if args.get_flag("delete") {
                let deleted = Store::delete(&path).map_err(|error| at_store(lang, error.into()))?;
                if deleted {
                    writeln!(out, "{}", lang.pick(
                        "History deleted. The next collection imports again what the journal still has.\nIf you turned the timer on, turn it off: systemctl --user disable --now verify-collect.timer",
                        "Histórico apagado. A próxima coleta importa de novo o que o journal ainda tiver.\nSe você ligou o timer, desligue: systemctl --user disable --now verify-collect.timer",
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

fn collect(lang: Lang) -> Result<(Store, Collected)> {
    let place = |error| at_store(lang, error);
    // First of all: without knowing whose name to hide, nothing is kept.
    let redactor = verify_collector::redactor().map_err(place)?;
    let mut store = Store::open(&store_path(lang)?, now()).map_err(place)?;
    let collected = verify_collector::collect(&mut store, &redactor, now()).map_err(place)?;
    Ok((store, collected))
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

fn explain(lang: Lang, error: &Error) -> String {
    match (lang, error) {
        (Lang::En, Error::TooLarge { megabytes }) => {
            format!("the file is over the {megabytes} MB limit")
        }
        (Lang::Pt, Error::TooLarge { megabytes }) => {
            format!("o arquivo passa do limite de {megabytes} MB")
        }
        (Lang::En, Error::NewerHistory) => "it was written by a newer version of Verify".to_owned(),
        (Lang::Pt, Error::NewerHistory) => {
            "ele foi gravado por uma versão mais nova do Verify".to_owned()
        }
        (Lang::En, Error::NotStarted { name, error }) => format!("could not run {name} ({error})"),
        (Lang::Pt, Error::NotStarted { name, error }) => {
            format!("não consegui executar o {name} ({error})")
        }
        (Lang::En, Error::Failed { name, message }) => format!("{name} failed: {message}"),
        (Lang::Pt, Error::Failed { name, message }) => format!("o {name} falhou: {message}"),
        (Lang::En, Error::Unreadable { name }) => {
            format!("Verify did not understand the answer of {name}")
        }
        (Lang::Pt, Error::Unreadable { name }) => {
            format!("o Verify não entendeu a resposta do {name}")
        }
        (Lang::En, Error::UnknownPerson) => {
            "the system did not tell your user name, so it could not be hidden".to_owned()
        }
        (Lang::Pt, Error::UnknownPerson) => {
            "o sistema não informou o seu nome de usuário, e sem ele não dá para ocultá-lo"
                .to_owned()
        }
        (Lang::En, Error::Database(error)) => format!("database error: {error}"),
        (Lang::Pt, Error::Database(error)) => format!("erro no banco de dados: {error}"),
        (_, Error::Io(error)) => error.to_string(),
    }
}
