//! When a change started to run, which decides whether it can explain an error.

use crate::timeline::Boot;

pub enum Effect {
    Boot(i64),
    Restart(i64),
    NotYet,
    Unknown,
}

/// When the change started to run, which is not when pacman installed it.
pub fn effect(
    change: i64,
    first_seen: i64,
    started: Option<i64>,
    kernel: bool,
    boots: &[Boot],
) -> Effect {
    // If the list does not reach the change, a boot in between may be missing.
    let covered = boots.iter().any(|boot| boot.start <= change);
    let next = boots.iter().filter(|boot| boot.start > change);
    let next = next.min_by_key(|boot| boot.start);
    let next_boot = next.map(|boot| boot.start);
    match (next_boot, started) {
        // It started at some moment before that, maybe even before the change.
        (Some(boot), _) if boot <= first_seen && next.is_some_and(|next| next.cut) => {
            Effect::Unknown
        }
        // A later restart does not count: the change was already in effect.
        (Some(boot), _) if boot <= first_seen && covered => Effect::Boot(boot),
        (Some(boot), _) if boot <= first_seen => Effect::Unknown,
        _ if kernel && covered => Effect::NotYet,
        _ if kernel => Effect::Unknown,
        (_, Some(start)) if start <= change => Effect::NotYet,
        (_, Some(start)) if start <= first_seen => Effect::Restart(start),
        _ => Effect::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_the_journal_erased_is_not_a_restart() {
        let boot = |start, cut| Boot {
            start,
            kernel: String::new(),
            cut,
        };
        let effect = |cut| effect(10, 30, None, true, &[boot(0, false), boot(20, cut)]);
        assert!(matches!(effect(false), Effect::Boot(20)));
        assert!(matches!(effect(true), Effect::Unknown));
        // Even cut, it proves that nothing restarted after it.
        let after = super::effect(25, 30, None, true, &[boot(20, true)]);
        assert!(matches!(after, Effect::NotYet));
    }
}
