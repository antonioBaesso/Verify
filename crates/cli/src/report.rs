//! `verify report`: shows the report and copies it if the person agrees.

use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::{Command, Stdio};

use verify_words::{Lang, report};

use crate::{Failure, Result};

/// Goes to the error output, so `verify report > file` keeps only the report.
pub fn print_notice(lang: Lang) {
    eprintln!("\n{}", report::notice(lang));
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
