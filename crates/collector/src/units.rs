//! Finds the failed systemd units, from the system and from the person.

use serde_json::Value;

use crate::journal::output;
use crate::{Error, Result};

const MAX_UNITS: usize = 200;

pub struct FailedUnit {
    pub name: String,
    /// When it failed, if systemd knows.
    pub since: Option<i64>,
}

/// Returns the failed units and how many could not be read.
pub fn failed() -> Result<(Vec<FailedUnit>, u64)> {
    let (mut units, mut skipped) = read("--system")?;
    let (more, more_skipped) = read("--user")?;
    units.extend(more);
    skipped += more_skipped;
    Ok((units, skipped))
}

fn read(scope: &str) -> Result<(Vec<FailedUnit>, u64)> {
    let list = output(
        "systemctl",
        &[
            scope,
            "list-units",
            "--failed",
            "--output=json",
            "--no-pager",
        ],
    )?;
    let (names, skipped) = names(&list).ok_or(Error::Unreadable { name: "systemctl" })?;
    if names.is_empty() {
        return Ok((Vec::new(), skipped));
    }
    let mut args = vec![
        scope,
        "show",
        "--timestamp=unix",
        "--property=Id,StateChangeTimestamp",
        "--",
    ];
    args.extend(names.iter().map(String::as_str));
    let details = output("systemctl", &args)?;
    let units = names.iter().map(|name| FailedUnit {
        name: name.clone(),
        since: since(&details, name),
    });
    Ok((units.collect(), skipped))
}

fn names(json: &str) -> Option<(Vec<String>, u64)> {
    let list: Value = serde_json::from_str(json).ok()?;
    let list = list.as_array()?;
    let units = list.iter().filter_map(|unit| unit["unit"].as_str());
    let names: Vec<_> = units.take(MAX_UNITS).map(str::to_owned).collect();
    let skipped = list.len() - names.len();
    Some((names, skipped as u64))
}

fn since(details: &str, name: &str) -> Option<i64> {
    let block = details
        .split("\n\n")
        .find(|b| b.lines().any(|l| l.strip_prefix("Id=") == Some(name)))?;
    let time = block
        .lines()
        .find_map(|l| l.strip_prefix("StateChangeTimestamp=@"))?;
    time.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_list_and_the_time_of_failure() {
        let list = r#"[{"unit":"a.service"},{"x":1},{"unit":"b.service"}]"#;
        assert_eq!(
            names(list),
            Some((vec!["a.service".to_owned(), "b.service".to_owned()], 1))
        );
        assert_eq!(names("[]"), Some((vec![], 0)));
        assert_eq!(names("garbage"), None);
        let details =
            "Id=a.service\nStateChangeTimestamp=@10\n\nId=b.service\nStateChangeTimestamp=\n";
        assert_eq!(since(details, "a.service"), Some(10));
        assert_eq!(since(details, "b.service"), None);
        assert_eq!(since(details, "c.service"), None);
    }
}
