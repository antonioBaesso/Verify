//! Finds the names that must not be kept: the person's and the machine's.

use std::fs;
use std::os::unix::fs::MetadataExt;

use verify_core::redact::Redactor;

use crate::journal::output;
use crate::{Error, Result};

/// Asks the system, not variables, which may be missing in a service. `getent` also knows accounts
/// that are not in `/etc/passwd`.
pub fn redactor() -> Result<Redactor> {
    let host = fs::read_to_string("/proc/sys/kernel/hostname")?;
    Ok(Redactor::new(&people()?, &host))
}

/// For names of packages. A machine named after its distribution would spoil names such as
/// `linux-cachyos`, and that name does not tell machines apart.
pub fn package_redactor() -> Result<Redactor> {
    let host = fs::read_to_string("/proc/sys/kernel/hostname")?;
    let system = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let host = if is_distribution(host.trim(), &system) {
        ""
    } else {
        &host
    };
    Ok(Redactor::new(&people()?, host))
}

fn is_distribution(host: &str, os_release: &str) -> bool {
    let value = |line: &str| {
        let value = line.strip_prefix("ID=").or(line.strip_prefix("ID_LIKE="))?;
        Some(value.trim_matches(['"', '\'']).to_owned())
    };
    let ids: Vec<_> = os_release.lines().filter_map(value).collect();
    ids.iter()
        .flat_map(|ids| ids.split(' '))
        .any(|id| id.eq_ignore_ascii_case(host))
}

fn people() -> Result<Vec<String>> {
    let uid = fs::metadata("/proc/self")?.uid().to_string();
    let people = names(&output("getent", &["passwd", "--", &uid])?);
    if people.is_empty() {
        return Err(Error::UnknownPerson);
    }
    Ok(people)
}

/// The user name and the full name in a `passwd` line.
fn names(line: &str) -> Vec<String> {
    let fields: Vec<_> = line.trim().split(':').collect();
    let full = fields.get(4).and_then(|gecos| gecos.split(',').next());
    let both = [fields.first().copied(), full].into_iter().flatten();
    both.filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_user_name_and_the_full_name() {
        assert_eq!(
            names("ana:x:1000:1000:Ana Souza,,,:/x:/bin/sh\n"),
            ["ana", "Ana Souza"]
        );
        assert_eq!(names("bia:x:1001:1001::/x:/bin/sh"), ["bia"]);
        assert!(names("").is_empty());
    }

    #[test]
    fn a_machine_can_be_named_after_its_distribution() {
        let system = "NAME=\"X\"\nID=cachyos\nID_LIKE=\"arch other\"\n";
        assert!(is_distribution("CachyOS", system));
        assert!(is_distribution("arch", system));
        assert!(!is_distribution("ship9", system));
        assert!(!is_distribution("", ""));
    }
}
