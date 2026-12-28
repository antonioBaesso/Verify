//! `verify history`

use std::io::{self, Write};

use verify_core::pacman::{Action, Change, History, Transaction};

use crate::lang::Lang;

pub fn print(
    out: &mut impl Write,
    lang: Lang,
    history: &History,
    limit: Option<usize>,
    details: bool,
) -> io::Result<()> {
    let total = history.transactions.len();
    let shown = limit.map_or(total, |limit| limit.min(total));

    for transaction in history.transactions.iter().rev().take(shown) {
        print_transaction(out, lang, transaction, details)?;
    }

    if total == 0 {
        writeln!(
            out,
            "{}",
            lang.pick("No transactions found.", "Nenhuma transação encontrada.")
        )?;
    } else {
        match lang {
            Lang::En => writeln!(out, "\nShowing {shown} of {total} transactions.")?,
            Lang::Pt => writeln!(out, "\nMostrando {shown} de {total} transações.")?,
        }
    }
    if history.unknown_lines > 0 {
        let label = lang.pick("Log lines not recognized", "Linhas do log não reconhecidas");
        writeln!(out, "{label}: {}.", history.unknown_lines)?;
    }
    Ok(())
}

fn print_transaction(
    out: &mut impl Write,
    lang: Lang,
    item: &Transaction,
    details: bool,
) -> io::Result<()> {
    let time: String = item.started_at.replace('T', " ").chars().take(16).collect();
    let status = if item.completed {
        ""
    } else {
        lang.pick("  [incomplete]", "  [incompleta]")
    };
    writeln!(out, "{time}  {}{status}", summary(lang, &item.changes))?;
    if details {
        for change in &item.changes {
            writeln!(out, "    {}", describe(lang, change))?;
        }
    }
    Ok(())
}

pub fn summary(lang: Lang, changes: &[Change]) -> String {
    let mut counts = [
        (lang.pick("upgraded", "atualizados"), 0),
        (lang.pick("installed", "instalados"), 0),
        (lang.pick("removed", "removidos"), 0),
        (lang.pick("downgraded", "revertidos"), 0),
        (lang.pick("reinstalled", "reinstalados"), 0),
    ];
    for change in changes {
        let index = match change.action {
            Action::Upgraded { .. } => 0,
            Action::Installed { .. } => 1,
            Action::Removed { .. } => 2,
            Action::Downgraded { .. } => 3,
            Action::Reinstalled { .. } => 4,
        };
        counts[index].1 += 1;
    }
    let parts: Vec<_> = counts
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(label, count)| format!("{label}: {count}"))
        .collect();
    if parts.is_empty() {
        lang.pick("no packages changed", "nenhum pacote alterado")
            .to_owned()
    } else {
        parts.join(", ")
    }
}

fn describe(lang: Lang, change: &Change) -> String {
    let (verb, versions) = action(lang, &change.action);
    format!("{verb:<12} {} {versions}", change.package)
}

/// What happened, in one word, and the versions.
pub fn action(lang: Lang, action: &Action) -> (&'static str, String) {
    match action {
        Action::Installed { version } => (lang.pick("installed", "instalado"), version.clone()),
        Action::Reinstalled { version } => {
            (lang.pick("reinstalled", "reinstalado"), version.clone())
        }
        Action::Removed { version } => (lang.pick("removed", "removido"), version.clone()),
        Action::Upgraded { from, to } => (
            lang.pick("upgraded", "atualizado"),
            format!("{from} -> {to}"),
        ),
        Action::Downgraded { from, to } => (
            lang.pick("downgraded", "revertido"),
            format!("{from} -> {to}"),
        ),
    }
}
