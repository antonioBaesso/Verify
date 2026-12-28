//! Finds the names that must not be kept: the person's and the machine's.

use std::fs;
use std::os::unix::fs::MetadataExt;

use verify_core::redact::Redactor;

use crate::journal::output;
use crate::{Error, Result};

/// Asks the system, not variables, which may be missing in a service. `getent` also knows accounts
/// that are not in `/etc/passwd`.
pub fn redactor() -> Result<Redactor> {
    let uid = fs::metadata("/proc/self")?.uid().to_string();
    let people = names(&output("getent", &["passwd", "--", &uid])?);
    if people.is_empty() {
        return Err(Error::UnknownPerson);
    }
    let host = fs::read_to_string("/proc/sys/kernel/hostname")?;
    Ok(Redactor::new(&people, &host))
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
}
