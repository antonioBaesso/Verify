use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use verify_core::pacman::{self, Action, Change, History, Transaction};

/// Meu PC funcionava ontem. O que mudou?
#[derive(Parser)]
#[command(name = "verify", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Lista as transações do pacman, da mais recente para a mais antiga
    Historico(HistoryArgs),
}

#[derive(Args)]
struct HistoryArgs {
    /// Quantas transações mostrar
    #[arg(short = 'n', long, default_value_t = 10, conflicts_with = "todas")]
    limite: usize,

    /// Mostra todas as transações
    #[arg(short, long)]
    todas: bool,

    /// Mostra cada pacote, com as versões
    #[arg(short, long)]
    detalhes: bool,

    /// Caminho do log do pacman
    #[arg(long, value_name = "ARQUIVO", default_value = "/var/log/pacman.log")]
    log: PathBuf,
}

fn main() -> ExitCode {
    let Command::Historico(args) = Cli::parse().command;

    let bytes = match fs::read(&args.log) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("Não consegui ler {}: {error}", args.log.display());
            return ExitCode::FAILURE;
        }
    };
    // Scripts de pacotes podem gravar bytes fora do UTF-8 no log.
    let history = pacman::parse_log(&String::from_utf8_lossy(&bytes));

    match print_history(&history, &args) {
        Ok(()) => ExitCode::SUCCESS,
        // Quem lia a saída fechou antes, como em `verify historico | head`.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Não consegui escrever a saída: {error}");
            ExitCode::FAILURE
        }
    }
}

fn print_history(history: &History, args: &HistoryArgs) -> io::Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    let total = history.transactions.len();
    let shown = if args.todas {
        total
    } else {
        args.limite.min(total)
    };

    for transaction in history.transactions.iter().rev().take(shown) {
        print_transaction(&mut out, transaction, args.detalhes)?;
    }

    if total == 0 {
        writeln!(out, "Nenhuma transação encontrada.")?;
    } else {
        writeln!(out, "\nMostrando {shown} de {total} transações.")?;
    }
    if history.unknown_lines > 0 {
        writeln!(
            out,
            "Linhas do log não reconhecidas: {}.",
            history.unknown_lines
        )?;
    }
    out.flush()
}

fn print_transaction(out: &mut impl Write, item: &Transaction, details: bool) -> io::Result<()> {
    let time: String = item.started_at.replace('T', " ").chars().take(16).collect();
    let status = if item.completed { "" } else { "  [incompleta]" };
    writeln!(out, "{time}  {}{status}", summary(&item.changes))?;
    if details {
        for change in &item.changes {
            writeln!(out, "    {}", describe(change))?;
        }
    }
    Ok(())
}

fn summary(changes: &[Change]) -> String {
    let mut counts = [
        ("atualizados", 0),
        ("instalados", 0),
        ("removidos", 0),
        ("revertidos", 0),
        ("reinstalados", 0),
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
        "nenhum pacote alterado".to_owned()
    } else {
        parts.join(", ")
    }
}

fn describe(change: &Change) -> String {
    let package = &change.package;
    match &change.action {
        Action::Installed { version } => format!("instalado    {package} {version}"),
        Action::Reinstalled { version } => format!("reinstalado  {package} {version}"),
        Action::Removed { version } => format!("removido     {package} {version}"),
        Action::Upgraded { from, to } => format!("atualizado   {package} {from} -> {to}"),
        Action::Downgraded { from, to } => format!("revertido    {package} {from} -> {to}"),
    }
}
