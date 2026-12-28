//! Command line, with help in the person's language.

use std::path::PathBuf;

use clap::{Arg, ArgAction, Command, value_parser};

use crate::lang::Lang;

pub fn command(lang: Lang) -> Command {
    let t = |en: &'static str, pt: &'static str| lang.pick(en, pt);
    Command::new("verify")
        .version(env!("CARGO_PKG_VERSION"))
        .about(t(
            "My computer worked yesterday. What changed?",
            "Meu PC funcionava ontem. O que mudou?",
        ))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("history")
                .about(t(
                    "Lists pacman transactions, newest first",
                    "Lista as transações do pacman, da mais recente para a mais antiga",
                ))
                .arg(limit(t(
                    "How many transactions to show",
                    "Quantas transações mostrar",
                )))
                .arg(
                    flag(
                        "all",
                        'a',
                        t("Shows every transaction", "Mostra todas as transações"),
                    )
                    .conflicts_with("limit"),
                )
                .arg(flag(
                    "details",
                    'd',
                    t(
                        "Shows each package and its versions",
                        "Mostra cada pacote, com as versões",
                    ),
                ))
                .arg(log(t("Path of the pacman log", "Caminho do log do pacman"))),
        )
}

fn limit(help: &'static str) -> Arg {
    Arg::new("limit")
        .short('n')
        .long("limit")
        .value_name("N")
        .default_value("10")
        .value_parser(value_parser!(usize))
        .help(help)
}

fn flag(name: &'static str, short: char, help: &'static str) -> Arg {
    Arg::new(name)
        .short(short)
        .long(name)
        .action(ArgAction::SetTrue)
        .help(help)
}

fn log(help: &'static str) -> Arg {
    Arg::new("log")
        .long("log")
        .value_name("FILE")
        .default_value("/var/log/pacman.log")
        .value_parser(value_parser!(PathBuf))
        .help(help)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_valid_in_both_languages() {
        command(Lang::En).debug_assert();
        command(Lang::Pt).debug_assert();
    }
}
