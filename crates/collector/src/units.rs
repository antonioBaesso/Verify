//! Finds the failed systemd units, from the system and from the person.

use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use crate::journal::{output, run};
use crate::{Error, Result};

const MAX_UNITS: usize = 200;
const DETAILS: &str = "--property=Names,Type,FragmentPath,SourcePath,ExecStart,\
    ExecMainStartTimestamp,InactiveExitTimestamp";

pub struct FailedUnit {
    pub name: String,
    /// Of the system, and not of the person.
    pub of_system: bool,
    /// When it failed, if systemd knows.
    pub since: Option<i64>,
}

/// What systemd knows about a unit, to find the package behind it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Details {
    /// Files that define it.
    pub files: Vec<String>,
    /// Path of the program it runs.
    pub command: Option<String>,
    pub started: Option<i64>,
    /// It does its work and ends, instead of staying on.
    pub runs_and_ends: bool,
}

/// Asks the system and the user managers, since an error does not tell which one has the unit. Also
/// returns how many units could not be read.
pub fn details(names: &[String]) -> Result<(HashMap<String, Details>, u64)> {
    let mut refused = BTreeSet::new();
    let mut found: HashMap<String, Details> = HashMap::new();
    for scope in ["--system", "--user"] {
        for names in names.chunks(MAX_UNITS) {
            let text = show(scope, names, &mut refused)?;
            for block in text.split("\n\n") {
                for name in names.iter().filter(|name| has_name(block, name)) {
                    let details = parse_details(block);
                    let known = found.entry(name.clone()).or_default();
                    known.files.extend(details.files);
                    known.command = known.command.take().or(details.command);
                    // Started in both: there is no way to tell which one failed.
                    known.started = known.started.xor(details.started);
                    known.runs_and_ends |= details.runs_and_ends;
                }
            }
        }
    }
    Ok((found, refused.len() as u64))
}

/// If the person turned on the collection every hour. `None` if systemd does not say.
pub fn timer_enabled() -> Result<Option<bool>> {
    // It ends with an error if the timer is off, which is normal here.
    let result = run(
        "systemctl",
        &["--user", "is-enabled", "verify-collect.timer"],
    )?;
    let answer = String::from_utf8_lossy(&result.stdout);
    Ok(match answer.trim() {
        "" => None,
        answer => Some(answer.starts_with("enabled")),
    })
}

/// A single name systemd refuses spoils the whole answer. Then it asks for one at a time.
fn show(scope: &str, names: &[String], refused: &mut BTreeSet<String>) -> Result<String> {
    let mut args = vec![scope, "show", "--timestamp=unix", DETAILS, "--"];
    args.extend(names.iter().map(String::as_str));
    let result = run("systemctl", &args)?;
    if result.status.success() {
        return Ok(String::from_utf8_lossy(&result.stdout).into_owned());
    }
    if let [name] = names {
        refused.insert(name.clone());
        return Ok(String::new());
    }
    let mut all = String::new();
    for name in names {
        all += &show(scope, std::slice::from_ref(name), refused)?;
        all += "\n\n";
    }
    Ok(all)
}

fn has_name(block: &str, name: &str) -> bool {
    let names = block.lines().find_map(|line| line.strip_prefix("Names="));
    names.is_some_and(|names| names.split(' ').any(|other| other == name))
}

fn parse_details(block: &str) -> Details {
    let value = |key: &str| {
        let mut fields = block.lines().filter_map(|line| line.split_once('='));
        let (_, value) = fields.find(|(name, _)| *name == key)?;
        Some(value).filter(|value| !value.is_empty())
    };
    let time = |key| value(key)?.strip_prefix('@')?.parse().ok();
    let files = ["FragmentPath", "SourcePath"].into_iter().filter_map(value);
    // Only the path: the arguments may hold a password.
    let command = value("ExecStart").and_then(|text| text.strip_prefix("{ path="));
    let command = command.and_then(|text| text.split(" ;").next());
    let started = time("ExecMainStartTimestamp").or_else(|| time("InactiveExitTimestamp"));
    Details {
        files: files.map(str::to_owned).collect(),
        command: command.map(str::to_owned),
        started,
        runs_and_ends: value("Type") == Some("oneshot"),
    }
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
        of_system: scope == "--system",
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

    #[test]
    fn reads_what_defines_a_unit() {
        let block = "Names=a.service b.service\nType=simple\nFragmentPath=/usr/lib/a.service\n\
                     SourcePath=\nInactiveExitTimestamp=@5\nExecMainStartTimestamp=@9\n\
                     ExecStart={ path=/usr/bin/a ; argv[]=/usr/bin/a --token x ; pid=0 }\n";
        assert!(has_name(block, "b.service") && !has_name(block, "service"));
        let details = Details {
            files: vec!["/usr/lib/a.service".to_owned()],
            command: Some("/usr/bin/a".to_owned()),
            started: Some(9),
            runs_and_ends: false,
        };
        assert_eq!(parse_details(block), details);
        let oneshot = parse_details(&block.replace("simple", "oneshot"));
        assert!(oneshot.runs_and_ends);
        assert_eq!(parse_details("Names=x.service\n"), Details::default());
    }
}
