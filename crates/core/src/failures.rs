//! What failed behind an error, and what is worth asking about it.

use crate::errors::ErrorGroup;

/// Their programs come from an image with its own files, not from the packages of the system.
const CONTAINERS: [&str; 3] = ["app-flatpak-", "docker-", "libpod-"];
/// Packages that run the programs of containers. What they depend on is not what failed.
const LAUNCHERS: [&str; 3] = ["flatpak", "docker", "podman"];
/// It only loads kernel modules, so its failure is the failure of a module. As the unit of an
/// `Origin`, it is always the one of the system: a person may give this name to their own.
pub const MODULE_LOADER: &str = "systemd-modules-load.service";
/// Units that only hold or report the failures of others.
const HOLDERS: [&str; 2] = ["user@", "systemd-coredump@"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Program,
    Unit,
    /// The running kernel.
    Kernel,
    /// The running kernel, when a module could not be loaded. The link is weaker: the module may
    /// come from another package.
    Module,
}

impl Part {
    /// Only changes when the computer restarts.
    pub fn is_kernel(self) -> bool {
        matches!(self, Self::Kernel | Self::Module)
    }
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
    /// Whether this package is the running kernel.
    pub fn is_kernel(&self, package: &str) -> bool {
        let mut owners = self.owners.iter();
        owners.any(|(owner, part)| owner == package && part.is_kernel())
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
            !LAUNCHERS.contains(&owner) && parts.any(|(_, part)| !part.is_kernel())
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

/// What the running kernel has to do with the error. `boots` are the known starts of the computer.
pub fn kernel_part(group: &ErrorGroup, boots: &[i64], now: i64) -> Option<Part> {
    let part = if is_from_kernel(group) {
        Part::Kernel
    } else if group.origin.unit == MODULE_LOADER {
        Part::Module
    } else {
        return None;
    };
    is_from_this_boot(group, boots, now).then_some(part)
}

/// Only the kernel writes without a program or a unit behind it.
pub fn is_from_kernel(group: &ErrorGroup) -> bool {
    group.key.program == "kernel" && unit(group).is_empty() && group.origin.program.is_empty()
}

/// Whether the error was seen since the computer started. Before that, it may be from another
/// kernel. One dated after now comes from a wrong clock, and its real time is not known.
fn is_from_this_boot(group: &ErrorGroup, boots: &[i64], now: i64) -> bool {
    let last = boots.iter().max();
    last.is_some_and(|boot| (*boot..=now).contains(&group.last_seen))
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
        assert_eq!(kernel_part(&kernel, &[1, 10], 10), Some(Part::Kernel));
        assert_eq!(kernel_part(&kernel, &[1, 11], 20), None);
        assert_eq!(kernel_part(&kernel, &[], 20), None);
        // The clock was ahead when it was seen.
        assert_eq!(kernel_part(&kernel, &[1], 9), None);
    }

    #[test]
    fn a_module_that_did_not_load_leads_to_the_running_kernel() {
        let part = |unit, about| kernel_part(&group("x", unit, ("", about)), &[1], 20);
        assert_eq!(part("init.scope", MODULE_LOADER), Some(Part::Module));
        // The name alone does not tell whose unit it is.
        assert_eq!(part(MODULE_LOADER, ""), None);
        assert_eq!(part("a.service", ""), None);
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
        assert!(!find("linux", Part::Module));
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
