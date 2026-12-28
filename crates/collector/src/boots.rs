//! Keeps when the computer started and with which kernel, because the journal erases it.

use serde_json::Value;
use verify_core::errors::RETENTION;
use verify_core::timeline::Boot;

use crate::journal::{output, run, text};
use crate::store::{Store, Writer};
use crate::{Error, Result, package_redactor};

/// A start of the computer. The journal erases the oldest entries, so the first one may be cut.
#[derive(Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub start: i64,
}

pub fn list() -> Result<Vec<Listed>> {
    let text = output(
        "journalctl",
        &["--list-boots", "--output=json", "--no-pager"],
    )?;
    parse_boots(&text).ok_or(Error::Unreadable { name: "journalctl" })
}

/// `None` if the answer makes no sense, an empty list if the journal is empty.
fn parse_boots(json: &str) -> Option<Vec<Listed>> {
    if json.trim().is_empty() {
        return Some(Vec::new());
    }
    let boots: Value = serde_json::from_str(json).ok()?;
    let boot = |boot: &Value| {
        let id = boot["boot_id"].as_str()?;
        let valid = !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit());
        let start = boot["first_entry"].as_i64()? / 1_000_000;
        valid.then(|| Listed {
            id: id.to_owned(),
            start,
        })
    };
    boots.as_array()?.iter().map(boot).collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Kernel {
    Version(String),
    /// The journal erased it or does not show it.
    Missing,
    Unreadable,
}

/// The version of the kernel of a boot.
fn kernel(boot: &str) -> Result<Kernel> {
    // It ends with an error if nothing is found, which is normal here.
    let result = run(
        "journalctl",
        &[
            &format!("--boot={boot}"),
            "--grep=^Linux version ",
            "--lines=+1",
            "--output=json",
            "--output-fields=MESSAGE",
            "--no-pager",
            "_TRANSPORT=kernel",
        ],
    )?;
    Ok(parse_kernel(&String::from_utf8_lossy(&result.stdout)))
}

fn parse_kernel(json: &str) -> Kernel {
    let Some(line) = json.lines().next() else {
        return Kernel::Missing;
    };
    // Only the version: the rest of the message tells who built it.
    let version = || {
        let entry: Value = serde_json::from_str(line).ok()?;
        let message = text(&entry["MESSAGE"])?;
        let version = message.strip_prefix("Linux version ")?.split(' ').next()?;
        let plain = |c: char| c.is_ascii_alphanumeric() || "._+~-".contains(c);
        let valid = (1..=100).contains(&version.len()) && version.chars().all(plain);
        valid.then(|| version.to_owned())
    };
    version().map_or(Kernel::Unreadable, Kernel::Version)
}

pub struct Seen {
    id: String,
    boot: Boot,
}

/// What is not known yet about the boots the journal still has, and how many answers about the
/// kernel made no sense. It asks the system, so it comes before the database is busy.
pub fn look(store: &Store, listed: &[Listed], now: i64) -> Result<(Vec<Seen>, u64)> {
    let known = store.boots()?;
    let mut found = Vec::new();
    let mut unread = 0;
    let oldest = listed.iter().map(|boot| boot.start).min();
    for boot in listed.iter().filter(|boot| boot.start >= now - RETENTION) {
        let start = boot.start.min(now);
        // The first time that was seen is the right one.
        if known
            .iter()
            .any(|(id, old)| *id == boot.id && old.start <= start)
        {
            continue;
        }
        let kernel = match kernel(&boot.id)? {
            Kernel::Version(kernel) => package_redactor()?.replace_names(&kernel),
            Kernel::Missing => String::new(),
            Kernel::Unreadable => {
                unread += 1;
                String::new()
            }
        };
        found.push(Seen {
            id: boot.id.clone(),
            boot: Boot {
                start,
                // The journal erases from the oldest boot on. If the first message of the kernel is
                // gone, the computer started before this time, and it is not known when.
                cut: kernel.is_empty() && oldest == Some(boot.start),
                kernel,
            },
        });
    }
    Ok((found, unread))
}

/// Keeps what was found. A boot without its beginning is only good for this time.
pub fn save(writer: &Writer, found: Vec<Seen>) -> Result<Vec<Boot>> {
    let (cut, whole): (Vec<_>, Vec<_>) = found.into_iter().partition(|seen| seen.boot.cut);
    for Seen { id, boot } in whole {
        writer.add_boot(&id, &boot)?;
    }
    let mut boots: Vec<_> = writer.boots()?.into_iter().map(|(_, boot)| boot).collect();
    boots.extend(cut.into_iter().map(|seen| seen.boot));
    boots.sort_by_key(|boot| boot.start);
    Ok(boots)
}

/// The boots the journal still has, with the start that was seen first: it erases the beginning of the
/// oldest one, which then seems to start later.
pub fn recent(writer: &Writer, listed: &[Listed], oldest_allowed: i64) -> Result<Vec<Boot>> {
    let known = writer.boots()?;
    let boot = |listed: &Listed| match known.iter().find(|(id, _)| *id == listed.id) {
        Some((_, boot)) => boot.clone(),
        None => Boot {
            start: listed.start,
            kernel: String::new(),
            // Only the ones past the time limit are not kept for another reason.
            cut: listed.start >= oldest_allowed,
        },
    };
    Ok(listed.iter().map(boot).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_makes_no_sense_is_not_an_empty_journal() {
        let boot = |id: &str, start| Listed {
            id: id.to_owned(),
            start,
        };
        let two =
            r#"[{"boot_id":"a1","first_entry":9000000},{"boot_id":"b2","first_entry":5000000}]"#;
        assert_eq!(parse_boots(two), Some(vec![boot("a1", 9), boot("b2", 5)]));
        assert_eq!(parse_boots("[]"), Some(vec![]));
        assert_eq!(parse_boots(""), Some(vec![]));
        let option = r#"[{"boot_id":"--flush","first_entry":1}]"#;
        for bad in ["garbage", r#"[{"x":1}]"#, option] {
            assert_eq!(parse_boots(bad), None);
        }
    }

    #[test]
    fn reads_only_the_version_of_the_kernel() {
        let kernel = |message: &str| parse_kernel(&format!(r#"{{"MESSAGE":"{message}"}}"#));
        let version = kernel("Linux version 7.4.0-3-x (someone@builder) (gcc)");
        assert_eq!(version, Kernel::Version("7.4.0-3-x".to_owned()));
        for bad in [
            "Linux version ",
            "other",
            "Linux version a\\u001bb c",
            "Linux version 7-a@b c",
        ] {
            assert_eq!(kernel(bad), Kernel::Unreadable);
        }
        assert_eq!(parse_kernel(""), Kernel::Missing);
    }
}
