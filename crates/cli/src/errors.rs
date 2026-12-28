//! `verify errors`, `verify collect` and `verify data`

use std::io::{self, Write};
use std::path::Path;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use verify_collector::{Collected, Summary};
use verify_core::errors::{Comparison, ErrorGroup, RETENTION, Source};

use crate::lang::Lang;

/// Accepts the formats of the pacman log and what a person would type.
pub fn parse_time(text: &str) -> Option<i64> {
    if let Ok(time) = Timestamp::strptime("%Y-%m-%dT%H:%M:%S%z", text) {
        return Some(time.as_second());
    }
    let local = DateTime::strptime("%Y-%m-%d %H:%M", text)
        .or_else(|_| {
            Date::strptime("%Y-%m-%d", text)
                .map(|date| date.to_datetime(jiff::civil::Time::midnight()))
        })
        .ok()?;
    Some(
        local
            .to_zoned_datetime(TimeZone::system())
            .ok()?
            .timestamp()
            .as_second(),
    )
}

fn show_time(seconds: i64) -> String {
    match Timestamp::from_second(seconds) {
        Ok(time) => time
            .to_zoned_datetime(TimeZone::system())
            .strftime("%Y-%m-%d %H:%M")
            .to_string(),
        Err(_) => "?".to_owned(),
    }
}

pub fn print(
    out: &mut impl Write,
    lang: Lang,
    change: i64,
    result: &Comparison,
    all: bool,
) -> io::Result<()> {
    let time = show_time(change);
    match lang {
        Lang::En => writeln!(out, "New errors since {time}: {}", result.new.len())?,
        Lang::Pt => writeln!(out, "Erros novos desde {time}: {}", result.new.len())?,
    }
    print_groups(out, lang, &result.new)?;
    match (lang, all) {
        (Lang::En, true) => writeln!(out, "\nAlready there before: {}", result.known.len())?,
        (Lang::Pt, true) => writeln!(out, "\nJá existiam antes: {}", result.known.len())?,
        (Lang::En, false) => writeln!(
            out,
            "\nAlready there before: {} (--all shows them)",
            result.known.len()
        )?,
        (Lang::Pt, false) => writeln!(
            out,
            "\nJá existiam antes: {} (--all mostra)",
            result.known.len()
        )?,
    }
    if all {
        print_groups(out, lang, &result.known)?;
    }
    if let Some(days) = result.short_history_days {
        match lang {
            Lang::En => writeln!(
                out,
                "\nWarning: there is little history before this date (days: {days}). Some \"new\" errors may be old ones."
            )?,
            Lang::Pt => writeln!(
                out,
                "\nAviso: há pouco histórico antes dessa data (dias: {days}). Alguns erros \"novos\" podem ser antigos."
            )?,
        }
    }
    Ok(())
}

fn print_groups(out: &mut impl Write, lang: Lang, groups: &[ErrorGroup]) -> io::Result<()> {
    for group in groups {
        let key = &group.key;
        // The unit goes first: systemd sets it, while a program can claim any name.
        let origin = match (key.unit.as_str(), key.program.as_str()) {
            (unit, "") => unit.to_owned(),
            ("", program) => program.to_owned(),
            (unit, program) => format!("{unit} ({program})"),
        };
        let text = match key.source {
            Source::FailedUnit => {
                lang.pick("the unit is in the failed state", "a unidade está em falha")
            }
            Source::Unreadable => lang.pick(
                "the message is too long to read",
                "a mensagem é grande demais para ler",
            ),
            Source::Message => &key.text,
        };
        writeln!(
            out,
            "\n  {}  {}x  {origin}\n    {text}",
            show_time(group.first_seen),
            group.count
        )?;
    }
    Ok(())
}

/// What the person needs to know about the limits of this collection.
pub fn print_warnings(
    out: &mut impl Write,
    lang: Lang,
    collected: &Collected,
    dropped: u64,
) -> io::Result<()> {
    if collected.limited {
        writeln!(
            out,
            "{}",
            lang.pick(
                "Warning: you can only see your own messages, not the ones from the system. Joining the systemd-journal group gives access.",
                "Aviso: você só vê as suas próprias mensagens, não as do sistema. Entrar no grupo systemd-journal dá acesso.",
            )
        )?;
    }
    if collected.stopped_early {
        let text = lang.pick(
            "There are more errors to read. Collect again.",
            "Há mais erros para ler. Colete de novo.",
        );
        writeln!(out, "{text}")?;
    }
    for (count, en, pt) in [
        (
            collected.unknown_lines,
            "System records not recognized",
            "Registros do sistema não reconhecidos",
        ),
        (
            dropped,
            "Errors not kept so far, because a program wrote too many different ones",
            "Erros não guardados até hoje, porque um programa gerou erros diferentes demais",
        ),
    ] {
        if count > 0 {
            writeln!(out, "{}: {count}.", lang.pick(en, pt))?;
        }
    }
    Ok(())
}

pub fn print_data(
    out: &mut impl Write,
    lang: Lang,
    path: &Path,
    summary: Option<&Summary>,
) -> io::Result<()> {
    let Some(summary) = summary else {
        return writeln!(
            out,
            "{}",
            lang.pick(
                "Verify keeps no data yet.",
                "O Verify ainda não guarda nenhum dado."
            )
        );
    };
    let never = || lang.pick("never", "nunca").to_owned();
    let days = RETENTION / (24 * 60 * 60);
    for (label, value) in [
        (lang.pick("File", "Arquivo"), path.display().to_string()),
        (
            lang.pick("Different errors", "Erros diferentes"),
            summary.groups.to_string(),
        ),
        (
            lang.pick("History since", "Histórico desde"),
            summary.history_start.map_or_else(never, show_time),
        ),
        (
            lang.pick("Last collection", "Última coleta"),
            summary.last_collection.map_or_else(never, show_time),
        ),
        (
            lang.pick("Kept for", "Prazo de guarda"),
            format!("{days} {}", lang.pick("days", "dias")),
        ),
    ] {
        writeln!(out, "{label}: {value}")?;
    }
    if summary.limited {
        writeln!(
            out,
            "{}",
            lang.pick(
                "Only your own messages were visible.",
                "Só as suas próprias mensagens estavam visíveis."
            )
        )?;
    }
    writeln!(
        out,
        "\n{}",
        lang.pick(
            "To delete everything: verify data --delete",
            "Para apagar tudo: verify data --delete"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_date_formats() {
        assert_eq!(parse_time("1970-01-02T00:00:00+0000"), Some(86_400));
        assert_eq!(parse_time("1970-01-01T21:00:00-0300"), Some(86_400));
        assert!(parse_time("2026-12-27").unwrap() < parse_time("2026-12-27 10:30").unwrap());
        for bad in ["", "yesterday", "2026-13-01", "2026-12-27 25:00"] {
            assert_eq!(parse_time(bad), None);
        }
    }
}
