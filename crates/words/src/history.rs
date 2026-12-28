//! Package changes in words.

use verify_core::pacman::{Action, Change};

use crate::Lang;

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
