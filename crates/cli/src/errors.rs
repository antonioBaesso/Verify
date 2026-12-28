//! `verify errors`, `verify collect` and `verify data`

use std::io::{self, Write};
use std::path::Path;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use verify_collector::{Collected, Summary};
use verify_core::errors::{ErrorGroup, ErrorKey, RETENTION, Source};
use verify_core::suspects::Suspects;

use crate::analysis::Analysis;
use crate::lang::Lang;
use crate::{explain, suspects};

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

pub fn show_time(seconds: i64) -> String {
    match Timestamp::from_second(seconds) {
        Ok(time) => time
            .to_zoned_datetime(TimeZone::system())
            .strftime("%Y-%m-%d %H:%M")
            .to_string(),
        Err(_) => "?".to_owned(),
    }
}

pub fn print(out: &mut impl Write, lang: Lang, analysis: &Analysis, all: bool) -> io::Result<()> {
    let (new, known) = (&analysis.errors.new, &analysis.errors.known);
    let label = lang.pick("New errors since", "Erros novos desde");
    writeln!(out, "{label} {}: {}", show_time(analysis.since), new.len())?;
    for (index, group) in new.iter().enumerate() {
        print_group(out, lang, group)?;
        if let Ok(all) = &analysis.suspects {
            print_suspects(out, lang, &all[index])?;
        }
    }
    let label = lang.pick("Already there before", "Já existiam antes");
    let hint = match all {
        true => "",
        false => lang.pick(" (--all shows them)", " (--all mostra)"),
    };
    writeln!(out, "\n{label}: {}{hint}", known.len())?;
    if all {
        for group in known {
            print_group(out, lang, group)?;
        }
    }
    let warnings = warnings(lang, analysis);
    if !warnings.is_empty() {
        writeln!(out, "\n{}", warnings.join("\n"))?;
    }
    Ok(())
}

fn print_group(out: &mut impl Write, lang: Lang, group: &ErrorGroup) -> io::Result<()> {
    writeln!(
        out,
        "\n  {}  {}x  {}\n    {}",
        show_time(group.first_seen),
        group.count,
        origin(&group.key),
        text(lang, &group.key)
    )
}

fn print_suspects(out: &mut impl Write, lang: Lang, found: &Suspects) -> io::Result<()> {
    if found.list.is_empty() {
        return writeln!(out, "    {}", suspects::none(lang));
    }
    writeln!(out, "    {}", lang.pick("Suspects:", "Suspeitos:"))?;
    for suspect in &found.list {
        let title = suspects::title(lang, suspect, str::to_owned);
        writeln!(out, "      {title}")?;
        for reason in &suspect.reasons {
            let reason = suspects::reason(lang, reason, str::to_owned);
            writeln!(out, "        - {reason}")?;
        }
    }
    if found.others > 0 {
        writeln!(out, "      {}", suspects::others(lang, found.others))?;
    }
    Ok(())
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
        Source::Unreadable => lang.pick(
            "the message is too long to read",
            "a mensagem é grande demais para ler",
        ),
        Source::Message => &key.text,
    }
}

/// What the person needs to know about the limits of this comparison.
pub fn warnings(lang: Lang, analysis: &Analysis) -> Vec<String> {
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
