//! Hides personal data again before it leaves the computer: the history may be from before a change
//! of name, and the log of pacman was never cleaned.

use crate::errors::ErrorGroup;
use crate::pacman::Action;
use crate::redact::Redactor;
use crate::suspects::{Reason, Suspect, Suspects};

/// New errors in a report, the newest ones.
pub const MAX_ERRORS: usize = 20;

pub struct Hide {
    /// For messages, programs and units.
    pub texts: Redactor,
    /// For names and versions of packages.
    pub packages: Redactor,
}

impl Hide {
    pub fn error(&self, group: &ErrorGroup) -> ErrorGroup {
        let mut group = group.clone();
        group.key.unit = self.texts.name(&group.key.unit);
        group.key.program = self.texts.name(&group.key.program);
        group.key.text = self.texts.message(&group.key.text);
        group
    }

    pub fn suspects(&self, found: &Suspects) -> Suspects {
        let hidden = found.others.iter();
        let hidden = hidden.map(|name| self.packages.replace_names(name));
        Suspects {
            list: found.list.iter().map(|item| self.suspect(item)).collect(),
            others: hidden.collect(),
        }
    }

    fn suspect(&self, suspect: &Suspect) -> Suspect {
        let mut suspect = suspect.clone();
        let hide = |text: &mut String| *text = self.packages.replace_names(text);
        hide(&mut suspect.change.package);
        match &mut suspect.change.action {
            Action::Installed { version }
            | Action::Reinstalled { version }
            | Action::Removed { version } => hide(version),
            Action::Upgraded { from, to } | Action::Downgraded { from, to } => {
                hide(from);
                hide(to);
            }
        }
        for reason in &mut suspect.reasons {
            if let Reason::DependencyOf(package) = reason {
                hide(package);
            }
        }
        suspect
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::{ErrorKey, Origin, Source};
    use crate::pacman::Change;
    use crate::suspects::Confidence;

    #[test]
    fn hides_the_person_in_every_text() {
        let redactor = || Redactor::new(&["zelda".to_owned()], "ship9");
        let hide = Hide {
            texts: redactor(),
            packages: redactor(),
        };
        let text = || "zelda-x".to_owned();
        let error = hide.error(&ErrorGroup {
            key: ErrorKey {
                source: Source::Message,
                program: text(),
                unit: text(),
                text: text(),
            },
            origin: Origin::default(),
            first_seen: 1,
            last_seen: 1,
            count: 1,
        });
        let suspect = |action| Suspect {
            change: Change {
                package: text(),
                action,
            },
            confidence: Confidence::Low,
            reasons: vec![Reason::DependencyOf(text())],
        };
        let upgraded = Action::Upgraded {
            from: text(),
            to: text(),
        };
        let removed = Action::Removed { version: text() };
        let suspects = hide.suspects(&Suspects {
            list: vec![suspect(upgraded), suspect(removed)],
            others: vec![text()],
        });
        let all = format!("{:?} {suspects:?}", error.key);
        assert!(!all.contains("zelda"), "{all}");
    }
}
