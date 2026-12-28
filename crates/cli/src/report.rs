//! `verify report`: a Markdown summary to share, always shown before it is copied.

use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::{Command, Stdio};

use verify_core::errors::ErrorGroup;
use verify_core::redact::Redactor;
use verify_core::suspects::Suspects;

use crate::analysis::Analysis;
use crate::lang::Lang;
use crate::{Failure, Result, errors, history, suspects};

/// A longer report would not fit in a forum post.
const MAX_ERRORS: usize = 20;

/// Hides personal data again at this point: the history may be from before a change of name.
pub struct Hide {
    pub texts: Redactor,
    pub packages: Redactor,
}

pub fn build(lang: Lang, analysis: &Analysis, hide: &Hide) -> String {
    let total = analysis.errors.new.len();
    let changes: Vec<_> = analysis
        .transactions
        .iter()
        .flat_map(|item| item.changes.iter().cloned())
        .collect();
    let mut lines = vec![
        lang.pick("## Verify report", "## Relatório do Verify")
            .to_owned(),
        String::new(),
    ];
    for (label, value) in [
        (
            lang.pick("Since", "Desde"),
            errors::show_time(analysis.since),
        ),
        (
            lang.pick("Packages", "Pacotes"),
            history::summary(lang, &changes),
        ),
        (lang.pick("New errors", "Erros novos"), total.to_string()),
    ] {
        lines.push(format!("- {label}: {value}"));
    }
    for warning in errors::warnings(lang, analysis) {
        lines.push(format!("- {warning}"));
    }
    for (index, group) in analysis.errors.new.iter().take(MAX_ERRORS).enumerate() {
        push_error(&mut lines, lang, group, hide);
        if let Ok(all) = &analysis.suspects {
            push_suspects(&mut lines, lang, &all[index], hide);
        }
    }
    lines.push(String::new());
    if total > MAX_ERRORS {
        let label = lang.pick(
            "Older new errors left out",
            "Erros novos mais antigos omitidos",
        );
        lines.push(format!("{label}: {}.\n", total - MAX_ERRORS));
    }
    lines.push(
        lang.pick(
            "A suspect is not proof: it only has a link to what failed.",
            "Suspeito não é culpado: ele só tem ligação com o que falhou.",
        )
        .to_owned(),
    );
    lines.join("\n") + "\n"
}

fn push_error(lines: &mut Vec<String>, lang: Lang, group: &ErrorGroup, hide: &Hide) {
    let mut group = group.clone();
    group.key.unit = hide.texts.name(&group.key.unit);
    group.key.program = hide.texts.name(&group.key.program);
    group.key.text = hide.texts.message(&group.key.text);
    let text = format!(
        "{}\n{}",
        errors::origin(&group.key),
        errors::text(lang, &group.key)
    );
    // Inside the fence a message cannot become a link, an image or a mention.
    let fence = "`".repeat(longest_run(&text, '`').max(2) + 1);
    let time = errors::show_time(group.first_seen);
    lines.push(format!("\n### {time}, {}x\n", group.count));
    lines.push(format!("{fence}text\n{text}\n{fence}\n"));
}

fn push_suspects(lines: &mut Vec<String>, lang: Lang, found: &Suspects, hide: &Hide) {
    if found.list.is_empty() {
        return lines.push(format!("{}.", suspects::none(lang)));
    }
    // Code, so a crafted version cannot become an image or a link.
    let name = |text: &str| format!("`{}`", hide.packages.replace_names(text).replace('`', "'"));
    lines.push(format!("{}\n", lang.pick("Suspects:", "Suspeitos:")));
    for suspect in &found.list {
        lines.push(format!("- {}", suspects::title(lang, suspect, name)));
        for reason in &suspect.reasons {
            lines.push(format!("  - {}", suspects::reason(lang, reason, name)));
        }
    }
    if found.others > 0 {
        lines.push(format!("- {}", suspects::others(lang, found.others)));
    }
}

fn longest_run(text: &str, wanted: char) -> usize {
    let runs = text.split(|c| c != wanted).map(str::len);
    runs.max().unwrap_or(0)
}

/// Goes to the error output, so `verify report > file` keeps only the report.
pub fn print_notice(lang: Lang) {
    let notice = lang.pick(
        "Read it before sharing. The cleaning only knows common formats: a name, a Wi-Fi network or a password may have stayed.",
        "Leia antes de compartilhar. A limpeza só conhece formatos comuns: um nome, uma rede Wi-Fi ou uma senha pode ter ficado.",
    );
    eprintln!("\n{notice}");
}

/// Copies only after a clear yes. Without an answer, nothing is copied.
pub fn confirm_and_copy(lang: Lang, report: &str) -> Result<()> {
    if !io::stdout().is_terminal() {
        // It went to a file or another program: the person has not seen it yet.
        eprintln!("\n{report}");
    }
    eprint!(
        "{} ",
        lang.pick("Copy this report? [y/N]", "Copiar este relatório? [s/N]")
    );
    let mut answer = String::new();
    io::stdin().lock().take(16).read_line(&mut answer)?;
    let answer = answer.trim().to_lowercase();
    if !["y", "yes", "s", "sim"].contains(&answer.as_str()) {
        eprintln!("{}", lang.pick("Nothing was copied.", "Nada foi copiado."));
        return Ok(());
    }
    copy(lang, report)?;
    eprintln!("{}", lang.pick("Copied.", "Copiado."));
    Ok(())
}

fn copy(lang: Lang, report: &str) -> Result<()> {
    for (session, program, args) in [
        ("WAYLAND_DISPLAY", "wl-copy", ["--type", "text/plain"]),
        ("DISPLAY", "xclip", ["-selection", "clipboard"]),
    ] {
        if std::env::var_os(session).is_none_or(|value| value.is_empty()) {
            continue;
        }
        let started = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match started {
            Ok(child) => child,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(not_copied(lang, program, &error.to_string())),
        };
        // Taken, so it closes at the end and the program knows the text is complete.
        let written = child
            .stdin
            .take()
            .map_or(Ok(()), |mut input| input.write_all(report.as_bytes()));
        let status = child.wait()?;
        return match written {
            Ok(()) if status.success() => Ok(()),
            Ok(()) => Err(not_copied(lang, program, &status.to_string())),
            Err(error) => Err(not_copied(lang, program, &error.to_string())),
        };
    }
    Err(Failure::Message(
        lang.pick(
            "Nothing was copied: it needs wl-clipboard (Wayland) or xclip (X11). You can also save it: verify report > report.md",
            "Nada foi copiado: é preciso ter o wl-clipboard (Wayland) ou o xclip (X11). Você também pode salvar: verify report > relatorio.md",
        )
        .to_owned(),
    ))
}

fn not_copied(lang: Lang, program: &str, reason: &str) -> Failure {
    let label = lang.pick("Nothing was copied", "Nada foi copiado");
    Failure::Message(format!("{label}: {program}: {reason}"))
}
