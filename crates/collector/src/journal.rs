//! Reads the errors in the journal through the JSON output of `journalctl`.

use std::io::{BufReader, Read};
use std::process::{Child, Command, Stdio};

use serde_json::Value;

use crate::lines::{Line, next_line};
use crate::{Error, Result};

/// Only the fields in use. The rest of the entry never reaches Verify.
const FIELDS: &str = "MESSAGE,SYSLOG_IDENTIFIER,_COMM,_SYSTEMD_UNIT,_SYSTEMD_USER_UNIT";

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub cursor: String,
    pub time: i64,
    pub program: String,
    pub unit: String,
    /// `None` if the journal did not hand over the text, for being too long.
    pub message: Option<String>,
}

pub struct Outcome {
    pub unknown_lines: u64,
    /// The person only sees their own messages, not the ones from the system.
    pub limited: bool,
    /// It stopped at the limit; the rest is left for the next collection.
    pub stopped_early: bool,
}

/// Reads the errors after `cursor`, calling `each` for every one, up to `max` entries.
pub fn read(
    cursor: Option<&str>,
    since: i64,
    max: u64,
    mut each: impl FnMut(Entry) -> Result<()>,
) -> Result<Outcome> {
    let mut command = Command::new("journalctl");
    command
        .args(["--priority=err", "--output=json", "--no-pager"])
        .arg(format!("--output-fields={FIELDS}"));
    match cursor {
        Some(cursor) => command.arg(format!("--after-cursor={cursor}")),
        None => command.arg(format!("--since=@{since}")),
    };
    let mut child = Running(
        command
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| Error::NotStarted {
                name: "journalctl",
                error,
            })?,
    );
    let stdout = child
        .0
        .stdout
        .take()
        .ok_or_else(|| failed("journalctl", ""))?;
    let stderr = child
        .0
        .stderr
        .take()
        .ok_or_else(|| failed("journalctl", ""))?;
    // Read in parallel: if one of the pipes filled up, journalctl would stop and wait.
    let warnings = std::thread::spawn(move || {
        let mut text = Vec::new();
        let mut stderr = stderr;
        let _ = stderr.by_ref().take(16 * 1024).read_to_end(&mut text);
        let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        String::from_utf8_lossy(&text).into_owned()
    });

    let mut reader = BufReader::new(stdout);
    let (mut read, mut unknown_lines, mut stopped_early) = (0, 0, false);
    while let Some(line) = next_line(&mut reader)? {
        match line {
            Line::Text(text) => match parse(&text) {
                Some(entry) => each(entry)?,
                None => unknown_lines += 1,
            },
            Line::TooLong => unknown_lines += 1,
        }
        read += 1;
        if read == max {
            stopped_early = true;
            let _ = child.0.kill();
            break;
        }
    }
    drop(reader);
    let status = child.0.wait()?;
    let warnings = warnings.join().unwrap_or_default();
    if !status.success() && !stopped_early {
        return Err(failed("journalctl", &warnings));
    }
    Ok(Outcome {
        unknown_lines,
        limited: warnings.contains("not seeing messages from other users"),
        stopped_early,
    })
}

/// The oldest entry the journal still keeps, in seconds.
pub fn oldest_entry() -> Result<Option<i64>> {
    let text = output(
        "journalctl",
        &["--list-boots", "--output=json", "--no-pager"],
    )?;
    first_entry(&text).ok_or(Error::Unreadable { name: "journalctl" })
}

/// `None` if the answer makes no sense, `Some(None)` if the journal is empty.
fn first_entry(json: &str) -> Option<Option<i64>> {
    if json.trim().is_empty() {
        return Some(None);
    }
    let boots: Value = serde_json::from_str(json).ok()?;
    let times: Option<Vec<i64>> = boots
        .as_array()?
        .iter()
        .map(|boot| boot["first_entry"].as_i64())
        .collect();
    Some(times?.into_iter().min().map(|micros| micros / 1_000_000))
}

/// Runs a short program and returns its output.
pub fn output(name: &'static str, args: &[&str]) -> Result<String> {
    let result = Command::new(name)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| Error::NotStarted { name, error })?;
    if !result.status.success() {
        return Err(failed(name, &String::from_utf8_lossy(&result.stderr)));
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

/// Ends the program if the reading stops because of an error.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn failed(name: &'static str, stderr: &str) -> Error {
    let line = stderr.lines().next().unwrap_or("");
    let message = line.chars().filter(|c| !c.is_control()).take(200).collect();
    Error::Failed { name, message }
}

fn parse(line: &str) -> Option<Entry> {
    let data: Value = serde_json::from_str(line).ok()?;
    let micros: i64 = data["__REALTIME_TIMESTAMP"].as_str()?.parse().ok()?;
    let field = |name: &str| text(&data[name]).filter(|text| !text.is_empty());
    Some(Entry {
        cursor: data["__CURSOR"].as_str()?.to_owned(),
        time: micros / 1_000_000,
        program: field("SYSLOG_IDENTIFIER")
            .or_else(|| field("_COMM"))
            .unwrap_or_default(),
        unit: field("_SYSTEMD_USER_UNIT")
            .or_else(|| field("_SYSTEMD_UNIT"))
            .unwrap_or_default(),
        message: text(&data["MESSAGE"]),
    })
}

/// The journal sends text, a list of bytes (outside UTF-8) or a list of repeated values.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(items) if items.first().is_some_and(Value::is_u64) => {
            let byte = |v: &Value| v.as_u64().and_then(|n| u8::try_from(n).ok());
            let bytes: Option<Vec<u8>> = items.iter().map(byte).collect();
            Some(String::from_utf8_lossy(&bytes?).into_owned())
        }
        Value::Array(items) => items.first().and_then(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(json: &str) -> Option<Option<String>> {
        let line =
            format!(r#"{{"__CURSOR":"c","__REALTIME_TIMESTAMP":"5000000","MESSAGE":{json}}}"#);
        parse(&line).map(|entry| entry.message)
    }

    #[test]
    fn reads_every_message_format() {
        let some = |text: &str| Some(Some(text.to_owned()));
        assert_eq!(message(r#""hi""#), some("hi"));
        assert_eq!(message("[104,105]"), some("hi"));
        assert_eq!(message(r#"["one","two"]"#), some("one"));
        assert_eq!(message("null"), Some(None));
        assert_eq!(message("[999]"), Some(None));
    }

    #[test]
    fn an_answer_that_makes_no_sense_is_not_an_empty_journal() {
        assert_eq!(
            first_entry(r#"[{"first_entry":9000000},{"first_entry":5000000}]"#),
            Some(Some(5))
        );
        assert_eq!(first_entry("[]"), Some(None));
        assert_eq!(first_entry("garbage"), None);
        assert_eq!(first_entry(r#"[{"x":1}]"#), None);
    }

    #[test]
    fn an_entry_without_cursor_or_time_is_refused() {
        for line in [
            "",
            "x",
            "[]",
            "{}",
            r#"{"__CURSOR":"c","__REALTIME_TIMESTAMP":"x"}"#,
        ] {
            assert_eq!(parse(line), None);
        }
    }

    #[test]
    fn prefers_the_user_unit() {
        let line = r#"{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1000000","_COMM":"p",
            "_SYSTEMD_UNIT":"user@1000.service","_SYSTEMD_USER_UNIT":"a.service"}"#;
        let entry = parse(line).unwrap();
        assert_eq!(
            (entry.time, entry.program.as_str(), entry.unit.as_str()),
            (1, "p", "a.service")
        );
    }
}
