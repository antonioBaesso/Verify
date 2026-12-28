//! Finds the packages behind what failed, asking systemd and pacman.

use std::collections::{BTreeSet, HashMap};
use std::fs;

use verify_core::errors::ErrorGroup;
use verify_core::failures::{self, Dependency, Failed, Part};
use verify_core::redact::Redactor;

use crate::packages::{self, Installed};
use crate::units::{self, Details};
use crate::{Result, redactor};

pub struct Origins {
    /// What is known about each error, in the same order.
    pub failed: Vec<Failed>,
    /// Answers of systemd and pacman that made no sense. A suspect may be missing because of them.
    pub unread: u64,
}

pub fn origins(groups: &[ErrorGroup], boots: &[i64]) -> Result<Origins> {
    if groups.is_empty() {
        return Ok(Origins {
            failed: Vec::new(),
            unread: 0,
        });
    }
    let redactor = redactor()?;
    let kernel = kernel_file()?;
    let names: Vec<_> = groups.iter().map(|g| unit_to_ask(g, &redactor)).collect();
    let asked: BTreeSet<_> = names.iter().flatten().cloned().collect();
    let (units, unread_units) = units::details(&Vec::from_iter(asked))?;

    let mut sources = Vec::new();
    for (group, name) in groups.iter().zip(&names) {
        let details = name.as_ref().and_then(|name| units.get(name));
        let files = if failures::is_from_kernel(group) {
            let current = failures::is_from_this_boot(group, boots);
            Vec::from_iter(current.then(|| (kernel.clone(), Part::Kernel)))
        } else if failures::is_from_container(group) {
            Vec::new()
        } else {
            files(&redactor.restore(&group.origin.program), details)
        };
        sources.push((files, details));
    }

    let files = sources.iter().flat_map(|(files, _)| files);
    let paths: BTreeSet<_> = files.map(|(path, _)| path.clone()).collect();
    let (owners, unread_owners) = packages::owners(&Vec::from_iter(paths))?;
    let installed = packages::installed()?;
    let dependents = installed.dependents();
    let failed = sources.into_iter().map(|(files, details)| {
        let mut packages: Vec<(String, Part)> = Vec::new();
        for (path, part) in files {
            let owner = owners.get(&path).map(|owner| (owner.clone(), part));
            packages.extend(owner.filter(|owner| !packages.contains(owner)));
        }
        Failed {
            dependencies: dependencies(&packages, &installed, &dependents),
            owners: packages,
            started: details.and_then(|details| details.started),
            runs_and_ends: details.is_some_and(|details| details.runs_and_ends),
        }
    });
    Ok(Origins {
        failed: failed.collect(),
        unread: unread_units + unread_owners + installed.unread,
    })
}

/// The files that lead to the package: the program that failed and what defines its unit.
fn files(program: &str, details: Option<&Details>) -> Vec<(String, Part)> {
    let program = match program {
        // Without the program that failed, the one the unit runs is the closest.
        "" => details.and_then(|details| details.command.as_deref()),
        program => Some(program),
    };
    let program = program.and_then(packages::path);
    let units = details.into_iter().flat_map(|details| &details.files);
    let units = units.filter_map(|file| packages::path(file));
    program
        .map(|path| (path, Part::Program))
        .into_iter()
        .chain(units.map(|path| (path, Part::Unit)))
        .collect()
}

fn dependencies(
    owners: &[(String, Part)],
    installed: &Installed,
    dependents: &HashMap<String, usize>,
) -> Vec<Dependency> {
    let names: BTreeSet<_> = owners.iter().map(|(owner, _)| owner).collect();
    let mut found = Vec::new();
    for owner in names {
        let needed = installed.dependencies(owner).into_iter();
        found.extend(needed.map(|package| Dependency {
            dependents: dependents.get(&package).copied().unwrap_or(0),
            needed_by: owner.clone(),
            package,
        }));
    }
    found
}

/// A file of the running kernel. After an upgrade without a restart it belongs to nobody.
fn kernel_file() -> Result<String> {
    let release = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    Ok(format!("/usr/lib/modules/{}/vmlinuz", release.trim()))
}

/// The name to look for in systemd. The history hides the instance of some units, but any instance
/// leads to the same files.
fn unit_to_ask(group: &ErrorGroup, redactor: &Redactor) -> Option<String> {
    let name = redactor.restore(failures::unit_to_blame(group)?);
    let (start, kind) = name.rsplit_once('.')?;
    let start = match start.split_once('@') {
        // systemd refuses these.
        Some(("", _) | (_, "")) => return None,
        Some((base, instance)) if instance.contains(['#', '<']) => format!("{base}@x"),
        _ => start.to_owned(),
    };
    let valid = |c: char| c.is_ascii_alphanumeric() || ":-_.\\@".contains(c);
    let name = format!("{start}.{kind}");
    (!start.is_empty() && !kind.is_empty() && name.chars().all(valid)).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use verify_core::errors::{ErrorKey, Origin, Source};

    #[test]
    fn asks_systemd_only_with_names_it_accepts() {
        let redactor = Redactor::new(&["ana".to_owned()], "ship9");
        let ask = |unit: &str| {
            let key = ErrorKey {
                source: Source::Message,
                program: String::new(),
                unit: redactor.name(unit),
                text: String::new(),
            };
            let group = ErrorGroup {
                key,
                origin: Origin::default(),
                first_seen: 0,
                last_seen: 0,
                count: 1,
            };
            unit_to_ask(&group, &redactor)
        };
        for (unit, asked) in [
            ("a.service", "a.service"),
            ("getty@7.service", "getty@x.service"),
            ("app-A@autostart.service", "app-A@autostart.service"),
            ("ship9-ana.service", "ship9-ana.service"),
        ] {
            assert_eq!(ask(unit).as_deref(), Some(asked));
        }
        let long = "a".repeat(99) + "@x.service";
        for other in [
            &long,
            "app-firefox-42.scope",
            "a b.service",
            "--help",
            "@.service",
            "@x.service",
            "a@.service",
        ] {
            assert_eq!(ask(other), None, "{other}");
        }
    }
}
