//! Command line, with help in the person's language.

use std::path::PathBuf;

use clap::{Arg, ArgAction, Command, value_parser};

use verify_words::Lang;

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
                .arg(log(lang)),
        )
        .subcommand(
            Command::new("errors")
                .about(t(
                    "Shows the errors that appeared after the last change",
                    "Mostra os erros que surgiram depois da última mudança",
                ))
                .arg(since(lang))
                .arg(flag(
                    "all",
                    'a',
                    t(
                        "Also shows the errors that were already there",
                        "Mostra também os erros que já existiam",
                    ),
                ))
                .arg(log(lang)),
        )
        .subcommand(
            Command::new("report")
                .about(t(
                    "Shows a summary to share in forums, without known personal data",
                    "Mostra um resumo para compartilhar em fóruns, sem os dados pessoais conhecidos",
                ))
                .arg(since(lang))
                .arg(flag(
                    "copy",
                    'c',
                    t(
                        "Copies the summary after you read it and agree",
                        "Copia o resumo depois que você ler e concordar",
                    ),
                ))
                .arg(log(lang)),
        )
        .subcommand(Command::new("collect").about(t(
            "Reads new errors and keeps them in the history",
            "Lê os erros recentes e guarda no histórico",
        )))
        .subcommand(
            Command::new("data")
                .about(t(
                    "Shows what Verify keeps about this computer",
                    "Mostra o que o Verify guarda sobre este computador",
                ))
                .arg(
                    Arg::new("delete")
                        .long("delete")
                        .action(ArgAction::SetTrue)
                        .help(t("Deletes the whole history and the chosen theme", "Apaga todo o histórico e o tema escolhido")),
                ),
        )
}

fn since(lang: Lang) -> Arg {
    Arg::new("since")
        .long("since")
        .value_name("DATE")
        .help(lang.pick(
            "Compares from this date on, as in \"2026-12-27\" or \"2026-12-27 10:30\"",
            "Compara a partir desta data, como \"2026-12-27\" ou \"2026-12-27 10:30\"",
        ))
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

fn log(lang: Lang) -> Arg {
    Arg::new("log")
        .long("log")
        .value_name("FILE")
        .default_value("/var/log/pacman.log")
        .value_parser(value_parser!(PathBuf))
        .help(lang.pick("Path of the pacman log", "Caminho do log do pacman"))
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
