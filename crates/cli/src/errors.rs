//! `verify errors`, `verify collect` and `verify data`

use std::io::{self, Write};
use std::path::Path;

use verify_collector::{Analysis, Summary, saved_theme};
use verify_core::errors::{ErrorGroup, RETENTION};
use verify_core::suspects::Suspects;
use verify_words::errors::{origin, show_time, text, warnings};
use verify_words::{Lang, suspects};

pub fn print(out: &mut impl Write, lang: Lang, analysis: &Analysis, all: bool) -> io::Result<()> {
    let (new, known) = (&analysis.errors.new, &analysis.errors.known);
    let label = lang.pick("New errors since", "Erros novos desde");
    let total = new.len() as u64 + analysis.errors.omitted;
    writeln!(out, "{label} {}: {total}", show_time(analysis.since))?;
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
    if !found.others.is_empty() {
        writeln!(out, "      {}", suspects::others(lang, found.others.len()))?;
    }
    Ok(())
}

pub fn print_data(
    out: &mut impl Write,
    lang: Lang,
    path: &Path,
    summary: Option<&Summary>,
) -> io::Result<()> {
    // What is inside is not shown: only the window knows if it is the name of a theme.
    let has_theme = saved_theme(path).is_some();
    if has_theme {
        let label = lang.pick(
            "Theme chosen for the window",
            "Tema escolhido para a janela",
        );
        writeln!(out, "{label}: {}", path.with_file_name("theme").display())?;
    }
    let delete = lang.pick(
        "To delete everything: verify data --delete",
        "Para apagar tudo: verify data --delete",
    );
    let Some(summary) = summary else {
        if has_theme {
            return writeln!(out, "\n{delete}");
        }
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
            lang.pick("Starts of the computer", "Inicializações do computador"),
            summary.boots.to_string(),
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
    writeln!(out, "\n{delete}")
}
