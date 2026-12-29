//! Fixed rules that point at the packages that may be behind an error. A suspect is not guilty:
//! each one carries its reasons, and without a link to what failed there is no suspect.

use crate::effect::{Effect, effect};
use crate::failures::{Failed, Part};
use crate::pacman::{Change, Transaction};
use crate::timeline::Boot;

const MAX_SUSPECTS: usize = 3;
/// An error this close to the moment the change took effect counts as "shortly after".
const SHORTLY: i64 = 60 * 60;
/// From this many packages on, a coincidence is likely.
const MANY_PACKAGES: usize = 20;

/// A transaction and when it started, in seconds since 1970.
pub struct Changes<'a> {
    pub time: i64,
    pub transaction: &'a Transaction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Owns(Part),
    /// This package failed and depends on the suspect.
    DependencyOf(String),
    /// Minutes between the computer starting with the change and the error.
    AfterBoot(i64),
    /// Minutes between the service starting with the change and the error.
    AfterRestart(i64),
    /// The packages changed at this time, before the period, but only took effect inside it.
    ChangedBefore(i64),
    /// Lowers the confidence: the service may still be running the old version.
    NotRestarted,
    /// Lowers the confidence: how many packages changed together.
    ManyPackages(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suspect {
    pub change: Change,
    pub confidence: Confidence,
    pub reasons: Vec<Reason>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Suspects {
    /// Strongest first. Empty if there is no clear suspect.
    pub list: Vec<Suspect>,
    /// Names of the other packages with a link, left out of the list.
    pub others: Vec<String>,
}

/// `changes` goes from oldest to newest and may start before `since`, the moment from which errors
/// are new: a kernel installed earlier can take effect after it. `boots` are the known starts of the
/// computer.
pub fn suspects(
    failed: &Failed,
    first_seen: i64,
    since: i64,
    changes: &[Changes],
    boots: &[Boot],
) -> Suspects {
    let mut found: Vec<(i32, Suspect)> = Vec::new();
    // Newest first, so it wins a tie.
    for group in changes.iter().rev().filter(|c| c.time <= first_seen) {
        let earlier = group.time < since;
        let total = group.transaction.changes.len();
        for change in &group.transaction.changes {
            let Some((score, reasons)) = links(failed, &change.package) else {
                continue;
            };
            let kernel = failed.is_kernel(&change.package);
            let started = failed.service_start();
            let effect = effect(group.time, first_seen, started, kernel, boots);
            // Without a restart, the new kernel never ran.
            if kernel && matches!(effect, Effect::NotYet) {
                continue;
            }
            // What was already running before the period is not what changed in it.
            let started = matches!(effect, Effect::Boot(at) | Effect::Restart(at) if at > since);
            if earlier && !started {
                continue;
            }
            let (score, mut reasons) = weigh(score, reasons, &effect, first_seen, total);
            if earlier {
                reasons.push(Reason::ChangedBefore(group.time));
            }
            let suspect = Suspect {
                change: change.clone(),
                confidence: match score {
                    3.. => Confidence::High,
                    2 => Confidence::Medium,
                    _ => Confidence::Low,
                },
                reasons,
            };
            // A package that changed more than once appears with its strongest change.
            let known = found
                .iter_mut()
                .find(|(_, known)| known.change.package == change.package);
            match known {
                Some(known) if known.0 < score => *known = (score, suspect),
                Some(_) => {}
                None => found.push((score, suspect)),
            }
        }
    }
    found.sort_by_key(|(score, suspect)| {
        let dependency = failed.dependency(&suspect.change.package);
        // On a tie, the most specific dependency comes first.
        let dependents = dependency.map_or(0, |item| item.dependents);
        (std::cmp::Reverse(*score), dependents)
    });
    let others = found.split_off(found.len().min(MAX_SUSPECTS));
    let others = others.into_iter().map(|(_, other)| other.change.package);
    Suspects {
        list: found.into_iter().map(|(_, suspect)| suspect).collect(),
        others: others.collect(),
    }
}

/// What ties a package to the failure. Owning a part is strong. Being a dependency, or the kernel
/// that did not load a module, is medium.
fn links(failed: &Failed, package: &str) -> Option<(i32, Vec<Reason>)> {
    let owned = failed.owners.iter().filter(|(owner, _)| owner == package);
    let owned: Vec<_> = owned.map(|(_, part)| Reason::Owns(*part)).collect();
    if !owned.is_empty() {
        let strong = owned.iter().any(|part| *part != Reason::Owns(Part::Module));
        return Some((if strong { 2 } else { 1 }, owned));
    }
    let needed_by = failed.dependency(package)?.needed_by.clone();
    Some((1, vec![Reason::DependencyOf(needed_by)]))
}

fn weigh(
    mut score: i32,
    mut reasons: Vec<Reason>,
    effect: &Effect,
    first_seen: i64,
    packages: usize,
) -> (i32, Vec<Reason>) {
    match effect {
        Effect::Boot(time) if first_seen - time <= SHORTLY => {
            score += 1;
            reasons.push(Reason::AfterBoot((first_seen - time) / 60));
        }
        Effect::Restart(time) if first_seen - time <= SHORTLY => {
            score += 1;
            reasons.push(Reason::AfterRestart((first_seen - time) / 60));
        }
        Effect::NotYet => {
            score -= 1;
            reasons.push(Reason::NotRestarted);
        }
        _ => {}
    }
    if packages >= MANY_PACKAGES {
        score -= 1;
        reasons.push(Reason::ManyPackages(packages));
    }
    (score, reasons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failures::Dependency;
    use crate::pacman::Action;

    const MINUTE: i64 = 60;
    const DAY: i64 = 24 * 60 * MINUTE;
    /// When the packages changed, in most tests.
    const CHANGE: i64 = 10 * DAY;

    fn whole(starts: &[i64]) -> Vec<Boot> {
        let boot = |start: &i64| Boot {
            start: *start,
            kernel: String::new(),
            cut: false,
        };
        starts.iter().map(boot).collect()
    }

    fn transaction(packages: &[&str], version: &str) -> Transaction {
        let changes = packages.iter().map(|package| Change {
            package: (*package).to_owned(),
            action: Action::Installed {
                version: version.to_owned(),
            },
        });
        Transaction {
            started_at: String::new(),
            completed: true,
            changes: changes.collect(),
        }
    }

    fn owned(package: &str, part: Part) -> Failed {
        Failed {
            owners: vec![(package.to_owned(), part)],
            ..Failed::default()
        }
    }

    fn needed(package: &str, dependents: usize) -> Dependency {
        Dependency {
            package: package.to_owned(),
            needed_by: "app".to_owned(),
            dependents,
        }
    }

    fn find(failed: &Failed, first_seen: i64, packages: &[&str], boots: &[i64]) -> Suspects {
        let boots = &whole(boots);
        let changes = [Changes {
            time: CHANGE,
            transaction: &transaction(packages, "1-1"),
        }];
        suspects(failed, first_seen, CHANGE, &changes, boots)
    }

    #[test]
    fn without_a_link_there_is_no_suspect() {
        let boots = [0, CHANGE + MINUTE];
        let at = CHANGE + 2 * MINUTE;
        for failed in [Failed::default(), owned("app", Part::Program)] {
            assert_eq!(find(&failed, at, &["other"], &boots), Suspects::default());
        }
        // Nothing changed, or it changed after the error.
        let failed = owned("app", Part::Program);
        assert_eq!(
            suspects(&failed, at, 0, &[], &whole(&boots)),
            Suspects::default()
        );
        assert_eq!(
            find(&failed, CHANGE - 1, &["app"], &boots),
            Suspects::default()
        );
    }

    #[test]
    fn the_owner_comes_before_a_dependency() {
        let mut failed = owned("app", Part::Program);
        failed.owners.push(("app".to_owned(), Part::Unit));
        failed.dependencies = vec![needed("lib", 1)];
        let found = find(&failed, CHANGE + DAY, &["lib", "x", "app"], &[]).list;
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].change.package, "app");
        assert_eq!(found[0].confidence, Confidence::Medium);
        assert_eq!(
            found[0].reasons,
            [Reason::Owns(Part::Program), Reason::Owns(Part::Unit)]
        );
        assert_eq!(found[1].change.package, "lib");
        assert_eq!(found[1].confidence, Confidence::Low);
        assert_eq!(found[1].reasons, [Reason::DependencyOf("app".to_owned())]);
    }

    #[test]
    fn at_most_three_with_the_most_specific_first() {
        let common = [("libc", 900), ("sh", 300), ("a", 2), ("b", 1), ("c", 5)];
        let mut failed = owned("app", Part::Program);
        failed.dependencies = common.map(|(name, total)| needed(name, total)).to_vec();
        let found = find(&failed, CHANGE, &["libc", "sh", "a", "b", "c"], &[]);
        let names = found.list.iter().map(|s| s.change.package.as_str());
        assert_eq!(Vec::from_iter(names), ["b", "a", "c"]);
        assert_eq!(found.others.len(), 2);
    }

    #[test]
    fn a_kernel_only_counts_after_a_boot() {
        let failed = owned("linux", Part::Kernel);
        let at = CHANGE + 5 * MINUTE;
        let find = |boots: &[i64]| find(&failed, at, &["linux"], boots);
        assert_eq!(find(&[0]), Suspects::default());
        assert_eq!(find(&[0, at + MINUTE]), Suspects::default());
        let found = find(&[0, at - 2 * MINUTE]).list;
        assert_eq!(found[0].confidence, Confidence::High);
        assert_eq!(
            found[0].reasons,
            [Reason::Owns(Part::Kernel), Reason::AfterBoot(2)]
        );
        // The journal forgot the first boots, so the time is not known.
        assert_eq!(
            find(&[at - 2 * MINUTE]).list[0].reasons,
            [Reason::Owns(Part::Kernel)]
        );
    }

    #[test]
    fn a_module_that_did_not_load_points_at_the_new_kernel() {
        let mut failed = owned("systemd", Part::Program);
        failed.owners.push(("linux".to_owned(), Part::Module));
        let at = CHANGE + 5 * MINUTE;
        let find = |boots: &[i64]| find(&failed, at, &["linux", "systemd"], boots).list;
        let found = find(&[0, at - MINUTE]);
        assert_eq!(found[1].change.package, "linux");
        assert_eq!(found[1].confidence, Confidence::Medium);
        assert_eq!(
            found[1].reasons,
            [Reason::Owns(Part::Module), Reason::AfterBoot(1)]
        );
        // The kernel needs a restart, but the program does not.
        let found = find(&[0]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].change.package, "systemd");
    }

    #[test]
    fn the_clock_of_a_service_starts_when_it_restarts() {
        let find = |started: i64, first_seen: i64| {
            let mut failed = owned("app", Part::Unit);
            failed.started = Some(started);
            find(&failed, first_seen, &["app"], &[0]).list.remove(0)
        };
        let late = CHANGE + 3 * DAY;
        let restarted = find(late, late + 7 * MINUTE);
        assert_eq!(restarted.confidence, Confidence::High);
        assert_eq!(restarted.reasons[1], Reason::AfterRestart(7));
        let much_later = find(CHANGE + 1, late);
        assert_eq!(much_later.confidence, Confidence::Medium);
        assert_eq!(much_later.reasons.len(), 1);
        let not_restarted = find(CHANGE - 1, CHANGE + MINUTE);
        assert_eq!(not_restarted.confidence, Confidence::Low);
        assert_eq!(not_restarted.reasons[1], Reason::NotRestarted);
        // It started again after the error: nothing is known about that moment.
        assert_eq!(find(late, CHANGE + MINUTE).reasons.len(), 1);
    }

    #[test]
    fn a_large_transaction_lowers_the_confidence() {
        let names: Vec<_> = (0..MANY_PACKAGES).map(|i| format!("p{i}")).collect();
        let packages: Vec<_> = names.iter().map(String::as_str).collect();
        let failed = owned("p1", Part::Program);
        let found = find(&failed, CHANGE + DAY, &packages, &[]).list;
        assert_eq!(found[0].confidence, Confidence::Low);
        assert_eq!(found[0].reasons[1], Reason::ManyPackages(MANY_PACKAGES));
        let found = find(&failed, CHANGE + DAY, &packages[1..], &[]).list;
        assert_eq!(found[0].confidence, Confidence::Medium);
    }

    #[test]
    fn a_package_that_changed_twice_appears_once_with_the_change_that_took_effect() {
        let (old, new) = (transaction(&["a"], "1-1"), transaction(&["a"], "2-1"));
        let changes = [(CHANGE, &old), (CHANGE + 2 * DAY, &new)]
            .map(|(time, transaction)| Changes { time, transaction });
        let find = |part| {
            let failed = owned("a", part);
            let boots = [0, CHANGE + DAY];
            let mut found =
                suspects(&failed, CHANGE + 3 * DAY, CHANGE, &changes, &whole(&boots)).list;
            assert_eq!(found.len(), 1);
            found.remove(0).change
        };
        assert_eq!(find(Part::Kernel), old.changes[0]);
        assert_eq!(find(Part::Program), new.changes[0]);
    }

    #[test]
    fn a_change_from_before_counts_if_it_took_effect_inside_the_period() {
        let old = transaction(&["linux"], "1-1");
        let changes = [Changes {
            time: CHANGE,
            transaction: &old,
        }];
        let find = |failed: &Failed, boot| {
            let since = CHANGE + DAY;
            suspects(failed, since + DAY, since, &changes, &whole(&[0, boot])).list
        };
        let kernel = owned("linux", Part::Kernel);
        let found = find(&kernel, CHANGE + 2 * DAY - MINUTE);
        let reasons = &found[0].reasons;
        assert_eq!(
            reasons[1..],
            [Reason::AfterBoot(1), Reason::ChangedBefore(CHANGE)]
        );
        // It was running before the period, or it is not known when it started.
        assert!(find(&kernel, CHANGE + MINUTE).is_empty());
        assert!(find(&owned("linux", Part::Program), CHANGE + 9 * DAY).is_empty());
    }

    #[test]
    fn a_restart_long_after_the_change_took_effect_proves_nothing() {
        let mut failed = owned("app", Part::Unit);
        failed.started = Some(CHANGE + 5 * DAY);
        let at = CHANGE + 5 * DAY + MINUTE;
        let found = find(&failed, at, &["app"], &[0, CHANGE + DAY]).list;
        assert_eq!(found[0].reasons, [Reason::Owns(Part::Unit)]);
    }
}
