//! `verify history`

use std::io::{self, Write};

use verify_core::pacman::{Change, History, Transaction};
use verify_words::Lang;
use verify_words::history::{action, summary};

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

fn describe(lang: Lang, change: &Change) -> String {
    let (verb, versions) = action(lang, &change.action);
    format!("{verb:<12} {} {versions}", change.package)
}
