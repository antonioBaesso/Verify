//! What a whole transaction did, from the changes of its packages.

use crate::pacman::{Action, Change, Transaction};

/// What a transaction did, if every package had the same kind of change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It may have brought new packages.
    Upgrade,
    Install,
    Remove,
    Downgrade,
    Reinstall,
    Mixed,
}

impl Transaction {
    pub fn kind(&self) -> Kind {
        let kind = |change: &Change| match change.action {
            Action::Upgraded { .. } => Kind::Upgrade,
            Action::Installed { .. } => Kind::Install,
            Action::Removed { .. } => Kind::Remove,
            Action::Downgraded { .. } => Kind::Downgrade,
            Action::Reinstalled { .. } => Kind::Reinstall,
        };
        let kinds = self.changes.iter().map(kind);
        let both = |one, other| match (one, other) {
            (one, other) if one == other => one,
            (Kind::Upgrade, Kind::Install) | (Kind::Install, Kind::Upgrade) => Kind::Upgrade,
            _ => Kind::Mixed,
        };
        kinds.reduce(both).unwrap_or(Kind::Mixed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_update_may_bring_new_packages() {
        let version = || "1-1".to_owned();
        let upgraded = || Action::Upgraded {
            from: version(),
            to: version(),
        };
        let installed = || Action::Installed { version: version() };
        let removed = || Action::Removed { version: version() };
        let kind = |actions: Vec<Action>| {
            let change = |action| Change {
                package: "a".to_owned(),
                action,
            };
            let changes = actions.into_iter().map(change).collect();
            Transaction {
                started_at: String::new(),
                completed: true,
                changes,
            }
            .kind()
        };
        assert_eq!(
            kind(vec![installed(), upgraded(), installed()]),
            Kind::Upgrade
        );
        assert_eq!(kind(vec![installed()]), Kind::Install);
        assert_eq!(kind(vec![removed(), installed(), removed()]), Kind::Mixed);
    }
}
