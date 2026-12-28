mod args;
mod history;
mod lang;
mod log_file;

use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::ArgMatches;

use crate::lang::Lang;

fn main() -> ExitCode {
    let lang = Lang::from_env();
    let matches = args::command(lang).get_matches();
    match run(lang, &matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(lang: Lang, matches: &ArgMatches) -> Result<(), String> {
    let mut out = BufWriter::new(io::stdout().lock());
    let written = match matches.subcommand() {
        Some(("history", args)) => {
            let path = args.get_one::<PathBuf>("log").expect("has a default");
            let log = log_file::read(path).map_err(|error| {
                cannot(lang, "read", "ler", &path.display().to_string(), &error)
            })?;
            let limit = args
                .get_one::<usize>("limit")
                .copied()
                .filter(|_| !args.get_flag("all"));
            history::print(&mut out, lang, &log, limit, args.get_flag("details"))
        }
        _ => unreachable!("clap requires a known subcommand"),
    };
    match written.and_then(|()| out.flush()) {
        // Whoever read the output closed it first, as in `verify history | head`.
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(cannot(
            lang,
            "write",
            "escrever",
            lang.pick("the output", "a saída"),
            &error,
        )),
        _ => Ok(()),
    }
}

fn cannot(lang: Lang, en: &str, pt: &str, what: &str, error: &dyn Error) -> String {
    match lang {
        Lang::En => format!("Could not {en} {what}: {error}"),
        Lang::Pt => format!("Não consegui {pt} {what}: {error}"),
    }
}
