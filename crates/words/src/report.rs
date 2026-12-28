//! A Markdown summary to share, always shown before it is copied.

use verify_collector::Analysis;
use verify_core::errors::ErrorGroup;
use verify_core::sharing::{Hide, MAX_ERRORS};
use verify_core::suspects::Suspects;

use crate::{Lang, errors, history, suspects};

pub fn build(lang: Lang, analysis: &Analysis, hide: &Hide) -> String {
    let listed = analysis.errors.new.len();
    let total = listed as u64 + analysis.errors.omitted;
    let changes: Vec<_> = analysis
        .transactions
        .iter()
        .flat_map(|(_, item)| item.changes.iter().cloned())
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
    for warning in errors::warnings_to_share(lang, analysis) {
        lines.push(format!("- {warning}"));
    }
    for (index, group) in analysis.errors.new.iter().take(MAX_ERRORS).enumerate() {
        push_error(&mut lines, lang, group, hide);
        if let Ok(all) = &analysis.suspects {
            push_suspects(&mut lines, lang, &all[index], hide);
        }
    }
    lines.push(String::new());
    if listed > MAX_ERRORS {
        let label = lang.pick(
            "Older new errors left out",
            "Erros novos mais antigos omitidos",
        );
        lines.push(format!("{label}: {}.\n", total - MAX_ERRORS as u64));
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
    let group = hide.error(group);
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
    let found = hide.suspects(found);
    if found.list.is_empty() {
        return lines.push(format!("{}.", suspects::none(lang)));
    }
    // Code, so a crafted version cannot become an image or a link.
    let name = |text: &str| format!("`{}`", text.replace('`', "'"));
    lines.push(format!("{}\n", lang.pick("Suspects:", "Suspeitos:")));
    for suspect in &found.list {
        lines.push(format!("- {}", suspects::title(lang, suspect, name)));
        for reason in &suspect.reasons {
            lines.push(format!("  - {}", suspects::reason(lang, reason, name)));
        }
    }
    if !found.others.is_empty() {
        lines.push(format!("- {}", suspects::others(lang, found.others.len())));
    }
}

fn longest_run(text: &str, wanted: char) -> usize {
    let runs = text.split(|c| c != wanted).map(str::len);
    runs.max().unwrap_or(0)
}

/// Goes with every report before it is shared.
pub fn notice(lang: Lang) -> &'static str {
    lang.pick(
        "Read it before sharing. The cleaning only knows common formats: a name, a Wi-Fi network or a password may have stayed.",
        "Leia antes de compartilhar. A limpeza só conhece formatos comuns: um nome, uma rede Wi-Fi ou uma senha pode ter ficado.",
    )
}
