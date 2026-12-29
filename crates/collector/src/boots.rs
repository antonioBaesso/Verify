//! Keeps when the computer started and with which kernel, because the journal erases it.

use serde_json::Value;
use verify_core::errors::RETENTION;
use verify_core::timeline::{Boot, Clock, clocks};

use crate::journal::{output, run, text};
use crate::store::{Store, Writer};
use crate::{Error, Result, package_redactor};

/// A start of the computer. The journal erases the oldest entries, so the first one may be cut.
#[derive(Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub start: i64,
    /// Time of its last entry, if the journal tells.
    pub last: Option<i64>,
    /// Unless it is right, `start` is only the closest that is known.
    pub clock: Clock,
    /// It was seen starting after now, which stays wrong when that time passes.
    pub ahead: bool,
}

/// Where the identifiers of the ones that were ahead are kept.
const AHEAD: &str = "ahead_boots";

/// Oldest first, in the order they happened even if the clock went back.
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
            last: boot["last_entry"].as_i64().map(|time| time / 1_000_000),
            clock: Clock::Right,
            ahead: false,
        })
    };
    boots.as_array()?.iter().map(boot).collect()
}

/// Corrects the starts with what is already known and with the order they happened. Returns since
/// when the journal has entries.
pub fn place(store: &Store, listed: &mut [Listed], now: i64) -> Result<Option<i64>> {
    let known = store.boots()?;
    let first_entries: Vec<_> = listed.iter().map(|boot| boot.start).collect();
    for boot in &mut *listed {
        // The journal erases the beginning of the oldest one, so the first time seen is the right one.
        if let Some((_, old)) = known.iter().find(|(id, _)| *id == boot.id) {
            boot.start = boot.start.min(old.start);
        }
    }
    let ahead = store.get(AHEAD)?.unwrap_or_default();
    for boot in &mut *listed {
        boot.ahead = ahead.split(' ').any(|id| id == boot.id);
    }
    // Only the current one: if the clock of now is behind, the others would also seem ahead.
    if let Some(current) = listed.last_mut() {
        current.ahead |= current.start > now;
    }
    settle(listed, now);
    let possible = listed.iter().zip(first_entries);
    let possible = possible.filter(|(boot, _)| boot.clock != Clock::Wrong);
    Ok(possible.map(|(_, first_entry)| first_entry).min())
}

/// A start with a wrong clock only keeps what is certain: it came before the next one, or before now.
fn settle(listed: &mut [Listed], now: i64) {
    let start = |boot: &Listed| if boot.ahead { i64::MAX } else { boot.start };
    let starts: Vec<_> = listed.iter().map(start).collect();
    for (boot, clock) in listed.iter_mut().zip(clocks(&starts, now)) {
        boot.clock = clock;
    }
    let mut latest = now;
    // The current one started after everything the one before wrote. If it is not clear which of the
    // two is wrong, this is the one that does not blame a kernel for the errors of another.
    if let [.., before, current] = listed
        && before.clock != Clock::Wrong
        && current.clock != Clock::Right
        && let Some(last) = before.last
        && (before.start..now).contains(&last)
    {
        current.start = last + 1;
        latest = current.start;
    }
    for boot in listed.iter_mut().rev() {
        let fits = boot.clock == Clock::Unclear && boot.start <= latest;
        if fits || boot.clock == Clock::Right {
            latest = boot.start - 1;
        } else {
            boot.start = latest;
        }
    }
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
        let start = boot.start;
        if boot.clock != Clock::Right {
            found.push(Seen {
                id: boot.id.clone(),
                boot: unsure(start),
            });
            continue;
        }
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

fn unsure(start: i64) -> Boot {
    Boot {
        start,
        kernel: String::new(),
        cut: true,
    }
}

/// Keeps what was found. A boot without its beginning is only good for this time, and one that was
/// kept with a wrong clock goes away. If it is not clear which one is wrong, what was kept stays.
pub fn save(writer: &Writer, found: Vec<Seen>, listed: &[Listed], now: i64) -> Result<Vec<Boot>> {
    for boot in listed.iter().filter(|boot| boot.clock == Clock::Wrong) {
        writer.remove_boot(&boot.id, now)?;
    }
    let ahead = listed.iter().filter(|boot| boot.ahead);
    let ahead: Vec<_> = ahead.map(|boot| boot.id.as_str()).collect();
    writer.set(AHEAD, &ahead.join(" "))?;
    let (cut, whole): (Vec<_>, Vec<_>) = found.into_iter().partition(|seen| seen.boot.cut);
    for Seen { id, boot } in whole {
        writer.add_boot(&id, &boot)?;
    }
    // The current one is the last: nothing started after it.
    let current = listed.last().map_or(now, |boot| boot.start);
    let doubtful = |id: &str| {
        let mut unsure = listed.iter().filter(|boot| boot.clock != Clock::Right);
        unsure.any(|boot| boot.id == id)
    };
    let kept = writer.boots()?.into_iter();
    let kept = kept.filter(|(id, boot)| boot.start <= current && !doubtful(id));
    let mut boots: Vec<_> = kept.map(|(_, boot)| boot).collect();
    boots.extend(cut.into_iter().map(|seen| seen.boot));
    boots.sort_by_key(|boot| boot.start);
    Ok(boots)
}

/// The boots the journal still has, with the start that was seen first: it erases the beginning of the
/// oldest one, which then seems to start later.
pub fn recent(writer: &Writer, listed: &[Listed], oldest_allowed: i64) -> Result<Vec<Boot>> {
    let known = writer.boots()?;
    let boot = |listed: &Listed| match known.iter().find(|(id, _)| *id == listed.id) {
        _ if listed.clock != Clock::Right => unsure(listed.start),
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
            last: None,
            clock: Clock::Right,
            ahead: false,
        };
        let two = r#"[{"boot_id":"a1","first_entry":9000000},
            {"boot_id":"b2","first_entry":5000000,"last_entry":7000000}]"#;
        let mut second = boot("b2", 5);
        second.last = Some(7);
        assert_eq!(parse_boots(two), Some(vec![boot("a1", 9), second]));
        assert_eq!(parse_boots("[]"), Some(vec![]));
        assert_eq!(parse_boots(""), Some(vec![]));
        let option = r#"[{"boot_id":"--flush","first_entry":1}]"#;
        for bad in ["garbage", r#"[{"x":1}]"#, option] {
            assert_eq!(parse_boots(bad), None);
        }
    }

    fn listed(starts: &[i64]) -> Vec<Listed> {
        let boot = |(id, start): (usize, &i64)| Listed {
            id: id.to_string(),
            start: *start,
            last: None,
            clock: Clock::Right,
            ahead: false,
        };
        starts.iter().enumerate().map(boot).collect()
    }

    #[test]
    fn a_start_with_a_wrong_clock_only_says_it_came_before_the_next() {
        let settled = |mut listed: Vec<Listed>, now| -> Vec<(i64, Clock)> {
            settle(&mut listed, now);
            let both = listed.iter().map(|boot| (boot.start, boot.clock));
            both.collect()
        };
        let sure = |start| (start, Clock::Right);
        let wrong = |start| (start, Clock::Wrong);
        assert_eq!(settled(listed(&[1, 5]), 9), [sure(1), sure(5)]);
        assert_eq!(
            settled(listed(&[1, 50, 5]), 9),
            [sure(1), wrong(4), sure(5)]
        );
        // That time already passed, so the last one may be the wrong one.
        let unclear = |start| (start, Clock::Unclear);
        assert_eq!(
            settled(listed(&[1, 50, 5]), 99),
            [sure(1), unclear(4), unclear(5)]
        );
        // The current one started far behind or ahead, and the others do not change.
        for start in [2, 50] {
            let mut boots = listed(&[10, 20, start]);
            assert_eq!(
                settled(listed(&[10, 20, start]), 30),
                [sure(10), sure(20), wrong(30)]
            );
            boots[1].last = Some(25);
            assert_eq!(settled(boots, 30), [sure(10), sure(20), wrong(26)]);
        }
        // One against one, but the current one still came after what the other wrote.
        let mut boots = listed(&[1, 50, 5]);
        boots[1].last = Some(60);
        assert_eq!(settled(boots, 99), [sure(1), unclear(50), unclear(61)]);
    }

    #[test]
    fn what_was_kept_stays_when_it_is_not_clear_which_clock_is_wrong() {
        let folder = std::env::temp_dir().join(format!("verify-boots-{}", std::process::id()));
        let path = folder.join("verify.sqlite");
        let mut store = Store::open(&path, 99).unwrap();
        let mut collect = |starts: &[i64]| -> (Vec<i64>, Vec<i64>) {
            let mut listed = listed(starts);
            place(&store, &mut listed, 99).unwrap();
            let writer = store.begin().unwrap();
            let boot = |item: &Listed| Seen {
                id: item.id.clone(),
                boot: Boot {
                    start: item.start,
                    kernel: "1".to_owned(),
                    cut: item.clock != Clock::Right,
                },
            };
            let found = listed.iter().map(boot).collect();
            let used = save(&writer, found, &listed, 99).unwrap();
            let kept = writer.boots().unwrap().into_iter();
            let kept = kept.map(|(_, boot)| boot.start).collect();
            writer.finish(99).unwrap();
            (used.iter().map(|boot| boot.start).collect(), kept)
        };
        assert_eq!(collect(&[1, 50]).1, [1, 50]);
        assert_eq!(collect(&[1, 50, 30]), (vec![1, 29, 30], vec![1, 50]));
        // Now most of them say that it was wrong.
        assert_eq!(collect(&[1, 50, 30, 40]).1, [1, 30, 40]);
        assert!(Store::delete(&path).unwrap());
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
