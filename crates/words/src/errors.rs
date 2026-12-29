//! Errors, warnings and problems in words.

use std::io::ErrorKind;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use verify_collector::{Analysis, Collected, Error};
use verify_core::errors::{ErrorKey, Source};

use crate::Lang;

pub fn show_time(seconds: i64) -> String {
    match Timestamp::from_second(seconds) {
        Ok(time) => time
            .to_zoned_datetime(TimeZone::system())
            .strftime("%Y-%m-%d %H:%M")
            .to_string(),
        Err(_) => "?".to_owned(),
    }
}

/// Where the error came from. The unit goes first: systemd sets it, while a program can claim any
/// name.
pub fn origin(key: &ErrorKey) -> String {
    match (key.unit.as_str(), key.program.as_str()) {
        (unit, "") => unit.to_owned(),
        ("", program) => program.to_owned(),
        (unit, program) => format!("{unit} ({program})"),
    }
}

pub fn text(lang: Lang, key: &ErrorKey) -> &str {
    match key.source {
        Source::FailedUnit => {
            lang.pick("the unit is in the failed state", "a unidade está em falha")
        }
        Source::FailedUserUnit => lang.pick(
            "the unit of your user, and not the one of the system, is in the failed state",
            "a unidade do seu usuário, e não a do sistema, está em falha",
        ),
        Source::Unreadable => lang.pick(
            "the message is too long to read",
            "a mensagem é grande demais para ler",
        ),
        Source::Message => &key.text,
    }
}

/// What the person needs to know about the limits of this comparison.
pub fn warnings(lang: Lang, analysis: &Analysis) -> Vec<String> {
    let mut found = comparison_warnings(lang, analysis);
    found.extend(data_warnings(lang, analysis, explain));
    found
}

/// The same, to be shared: without what the programs of the system answered, which nobody cleaned.
pub fn warnings_to_share(lang: Lang, analysis: &Analysis) -> Vec<String> {
    let mut found = comparison_warnings(lang, analysis);
    found.extend(data_warnings(lang, analysis, explain_briefly));
    found
}

fn comparison_warnings(lang: Lang, analysis: &Analysis) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(days) = analysis.errors.short_history_days {
        found.push(match lang {
            Lang::En => format!(
                "Warning: there is little history before this date (days: {days}). Some \"new\" errors may be old ones."
            ),
            Lang::Pt => format!(
                "Aviso: há pouco histórico antes dessa data (dias: {days}). Alguns erros \"novos\" podem ser antigos."
            ),
        });
    }
    if analysis.clock_was_ahead {
        found.push(
            lang.pick(
                "Warning: this date is in the future, so no error counts as new. If it came from the pacman log, the clock was ahead: choose an earlier date.",
                "Aviso: esta data está no futuro, então nenhum erro conta como novo. Se ela veio do log do pacman, o relógio estava adiantado: escolha uma data anterior.",
            )
            .to_owned(),
        );
    }
    found
}

/// What may be missing in the data, no matter what it is compared with.
pub fn data_warnings(
    lang: Lang,
    analysis: &Analysis,
    explain: fn(Lang, &Error) -> String,
) -> Vec<String> {
    let mut found = Vec::new();
    if analysis.errors.omitted > 0 {
        let label = lang.pick(
            "There are too many new errors. The oldest ones of each unit were left out",
            "Há erros novos demais. Os mais antigos de cada unidade ficaram de fora",
        );
        found.push(format!("{label}: {}.", analysis.errors.omitted));
    }
    if let Err(error) = &analysis.suspects {
        let label = lang.pick(
            "Warning: could not look for suspects",
            "Aviso: não consegui procurar os suspeitos",
        );
        found.push(format!("{label}: {}.", explain(lang, error)));
    }
    if analysis.unread > 0 {
        let label = lang.pick(
            "Answers of systemd or pacman not recognized, so a suspect may be missing",
            "Respostas do systemd ou do pacman não reconhecidas, então pode faltar um suspeito",
        );
        found.push(format!("{label}: {}.", analysis.unread));
    }
    found.extend(collection_warnings(
        lang,
        &analysis.collected,
        analysis.dropped,
    ));
    if analysis.unknown_lines > 0 {
        let label = lang.pick(
            "Pacman log lines not recognized",
            "Linhas do log do pacman não reconhecidas",
        );
        found.push(format!("{label}: {}.", analysis.unknown_lines));
    }
    found
}

/// What the person needs to know about the limits of this collection.
pub fn collection_warnings(lang: Lang, collected: &Collected, dropped: u64) -> Vec<String> {
    let mut found = Vec::new();
    if collected.limited {
        found.push(lang.pick(
            "Warning: you can only see your own messages, not the ones from the system. Joining the systemd-journal group gives access.",
            "Aviso: você só vê as suas próprias mensagens, não as do sistema. Entrar no grupo systemd-journal dá acesso.",
        ).to_owned());
    }
    if collected.stopped_early {
        found.push(
            lang.pick(
                "There are more errors to read. Collect again.",
                "Há mais erros para ler. Colete de novo.",
            )
            .to_owned(),
        );
    }
    for (count, en, pt) in [
        (
            collected.unknown_lines,
            "System records not recognized",
            "Registros do sistema não reconhecidos",
        ),
        (
            collected.wrong_clocks,
            "Starts of the computer left out, because the clock was or may have been wrong",
            "Inicializações do computador deixadas de fora, porque o relógio estava ou podia estar errado",
        ),
        (
            dropped,
            "Errors not kept so far, because a program wrote too many different ones",
            "Erros não guardados até hoje, porque um programa gerou erros diferentes demais",
        ),
    ] {
        if count > 0 {
            found.push(format!("{}: {count}.", lang.pick(en, pt)));
        }
    }
    found
}

/// Why something failed, in words.
pub fn explain(lang: Lang, error: &Error) -> String {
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
        (_, Error::Io(error)) => match error.kind() {
            ErrorKind::NotFound => lang.pick("it does not exist", "não existe"),
            ErrorKind::PermissionDenied => {
                lang.pick("you do not have permission", "você não tem permissão")
            }
            _ => return error.to_string(),
        }
        .to_owned(),
    }
}

/// Only which program failed. Its own words may name the person.
fn explain_briefly(lang: Lang, error: &Error) -> String {
    match error {
        Error::Failed { name, .. } | Error::NotStarted { name, .. } => match lang {
            Lang::En => format!("{name} failed"),
            Lang::Pt => format!("o {name} falhou"),
        },
        Error::Io(_) => lang
            .pick("a file could not be read", "não consegui ler um arquivo")
            .to_owned(),
        Error::Database(_) => lang
            .pick("database error", "erro no banco de dados")
            .to_owned(),
        _ => explain(lang, error),
    }
}
