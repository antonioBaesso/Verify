//! What failed behind an error, and what is worth asking about it.

use crate::errors::ErrorGroup;

/// Their programs come from an image with its own files, not from the packages of the system.
const CONTAINERS: [&str; 3] = ["app-flatpak-", "docker-", "libpod-"];
/// Packages that run the programs of containers. What they depend on is not what failed.
const LAUNCHERS: [&str; 3] = ["flatpak", "docker", "podman"];
/// Units that only hold or report the failures of others.
const HOLDERS: [&str; 2] = ["user@", "systemd-coredump@"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Program,
    Unit,
    /// The running kernel.
    Kernel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub package: String,
    /// The owner that needs it.
    pub needed_by: String,
    /// How many installed packages need it. What everything needs says little about one failure.
    pub dependents: usize,
}

/// What is known about the thing that failed. Everything empty means "I don't know".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Failed {
    /// Packages that own a part of it.
    pub owners: Vec<(String, Part)>,
    /// Direct dependencies of the owners.
    pub dependencies: Vec<Dependency>,
    /// The last time the unit started.
    pub started: Option<i64>,
    /// The unit does its work and ends, instead of staying on.
    pub runs_and_ends: bool,
}

impl Failed {
    pub fn is_kernel(&self) -> bool {
        self.owners.iter().any(|(_, part)| *part == Part::Kernel)
    }

    /// The last start of a service that stays on. One that runs and ends always starts shortly
    /// before its errors, which would prove nothing.
    pub fn service_start(&self) -> Option<i64> {
        self.started.filter(|_| !self.runs_and_ends)
    }

    /// The dependency on this package, if it can explain the failure. What a kernel depends on
    /// only prepares its files, and does not run with it.
    pub fn dependency(&self, package: &str) -> Option<&Dependency> {
        let runs_with = |owner: &str| {
            let mut parts = self.owners.iter().filter(|(name, _)| name == owner);
            !LAUNCHERS.contains(&owner) && parts.any(|(_, part)| *part != Part::Kernel)
        };
        let mut all = self.dependencies.iter();
        all.find(|item| item.package == package && runs_with(&item.needed_by))
    }
}

/// The unit an error is about, which may not be the one that wrote it.
pub fn unit(group: &ErrorGroup) -> &str {
    match group.origin.unit.as_str() {
        "" => &group.key.unit,
        unit => unit,
    }
}

/// Only the kernel writes without a program or a unit behind it.
pub fn is_from_kernel(group: &ErrorGroup) -> bool {
    group.key.program == "kernel" && unit(group).is_empty() && group.origin.program.is_empty()
}

/// Whether the error was seen since the computer started. Before that, it may be from another
/// kernel.
pub fn is_from_this_boot(group: &ErrorGroup, boots: &[i64]) -> bool {
    let last = boots.iter().max();
    last.is_some_and(|boot| group.last_seen >= *boot)
}

pub fn is_from_container(group: &ErrorGroup) -> bool {
    let unit = unit(group);
    CONTAINERS.iter().any(|start| unit.starts_with(start))
}

/// The unit whose definition can explain the error, if there is one.
pub fn unit_to_blame(group: &ErrorGroup) -> Option<&str> {
    let unit = unit(group);
    let holder = HOLDERS.iter().any(|start| unit.starts_with(start));
    (!unit.is_empty() && !holder && !is_from_container(group)).then_some(unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::{ErrorKey, Origin, Source};

    fn group(program: &str, unit: &str, origin: (&str, &str)) -> ErrorGroup {
        ErrorGroup {
            key: ErrorKey {
                source: Source::Message,
                program: program.to_owned(),
                unit: unit.to_owned(),
                text: String::new(),
            },
            origin: Origin {
                program: origin.0.to_owned(),
                unit: origin.1.to_owned(),
            },
            first_seen: 5,
            last_seen: 10,
            count: 1,
        }
    }

    #[test]
    fn some_units_cannot_explain_a_failure() {
        let blamed = |unit, about| unit_to_blame(&group("", unit, ("", about))).map(str::to_owned);
        assert_eq!(blamed("a.service", "").as_deref(), Some("a.service"));
        let about = blamed("init.scope", "b.service");
        assert_eq!(about.as_deref(), Some("b.service"));
        for other in [
            "",
            "user@#.service",
            "app-flatpak-org.x@#.service",
            "systemd-coredump@#-#.service",
        ] {
            assert_eq!(blamed(other, ""), None, "{other}");
        }
    }

    #[test]
    fn tells_the_messages_of_the_running_kernel() {
        assert!(is_from_kernel(&group("kernel", "", ("", ""))));
        assert!(!is_from_kernel(&group("kernel", "a.service", ("", ""))));
        assert!(!is_from_kernel(&group("kernel", "", ("/usr/bin/a", ""))));
        let kernel = group("kernel", "", ("", ""));
        assert!(is_from_this_boot(&kernel, &[1, 10]));
        assert!(!is_from_this_boot(&kernel, &[1, 11]));
        assert!(!is_from_this_boot(&kernel, &[]));
    }

    #[test]
    fn some_dependencies_do_not_run_with_what_failed() {
        let find = |owner: &str, part| {
            let failed = Failed {
                owners: vec![(owner.to_owned(), part)],
                dependencies: vec![Dependency {
                    package: "lib".to_owned(),
                    needed_by: owner.to_owned(),
                    dependents: 1,
                }],
                ..Failed::default()
            };
            failed.dependency("lib").is_some()
        };
        assert!(find("app", Part::Program));
        assert!(!find("linux", Part::Kernel));
        assert!(!find("flatpak", Part::Program));
    }

    #[test]
    fn the_start_of_a_unit_that_runs_and_ends_proves_nothing() {
        let mut failed = Failed {
            started: Some(1),
            ..Failed::default()
        };
        assert_eq!(failed.service_start(), Some(1));
        failed.runs_and_ends = true;
        assert_eq!(failed.service_start(), None);
    }
}
