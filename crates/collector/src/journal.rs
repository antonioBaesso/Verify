//! Reads the errors in the journal through the JSON output of `journalctl`.

use std::io::{BufReader, Read};
use std::process::{Child, Command, Output, Stdio};

use serde_json::Value;
use verify_core::failures::MODULE_LOADER;

use crate::lines::{Line, next_line};
use crate::{Error, Result};

/// Only the fields in use. The rest of the entry never reaches Verify.
const FIELDS: &str = "MESSAGE,SYSLOG_IDENTIFIER,_COMM,_EXE,_TRANSPORT,_SYSTEMD_UNIT,_SYSTEMD_USER_UNIT,\
    UNIT,USER_UNIT,COREDUMP_EXE,COREDUMP_UNIT,COREDUMP_USER_UNIT";
/// These write about the failures of others.
const COREDUMP: &str = "/usr/lib/systemd/systemd-coredump";
const MANAGERS: [&str; 2] = [
    "/usr/lib/systemd/systemd",
    "/usr/lib/systemd/systemd-executor",
];

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub cursor: String,
    pub time: i64,
    pub program: String,
    pub unit: String,
    /// The program and the unit that failed, which may not be the ones that wrote the message.
    pub failed_program: String,
    pub failed_unit: String,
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

/// Runs a short program, whatever its exit code.
pub fn run(name: &'static str, args: &[&str]) -> Result<Output> {
    Command::new(name)
        .args(args)
        .env("LC_ALL", "C")
        // With it, pacman breaks its answer in columns.
        .env_remove("COLUMNS")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| Error::NotStarted { name, error })
}

/// Runs a short program and returns its output.
pub fn output(name: &'static str, args: &[&str]) -> Result<String> {
    let result = run(name, args)?;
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
    let own = |name: &str| field(name).unwrap_or_default();
    let (writer, unit, user_unit) = (own("_EXE"), own("_SYSTEMD_UNIT"), own("_SYSTEMD_USER_UNIT"));
    // Only the journal writes the fields that start with `_`. The others count when these confirm
    // who sent them. It is not proof: a person can still run a program with other code inside.
    let of_person = |name: &str| field(name).filter(|unit| unit != MODULE_LOADER && is_unit(unit));
    let (failed_program, failed_unit) = match writer.as_str() {
        COREDUMP if unit.starts_with("systemd-coredump@") => (
            own("COREDUMP_EXE"),
            match field("COREDUMP_USER_UNIT") {
                Some(_) => of_person("COREDUMP_USER_UNIT").unwrap_or_default(),
                None => own("COREDUMP_UNIT"),
            },
        ),
        manager if MANAGERS.contains(&manager) && user_unit == "init.scope" => {
            (String::new(), of_person("USER_UNIT").unwrap_or_default())
        }
        manager if MANAGERS.contains(&manager) && unit == "init.scope" => {
            (String::new(), own("UNIT"))
        }
        reporter if reporter == COREDUMP || MANAGERS.contains(&reporter) => Default::default(),
        _ if unit == MODULE_LOADER => (writer, unit),
        _ => (writer, String::new()),
    };
    // Without a name that is certain, the errors of the person do not mix with the ones the system
    // manager writes, which have the same unit.
    let named = MANAGERS.contains(&own("_EXE").as_str()) && of_person("USER_UNIT").is_some();
    let doubtful = user_unit == MODULE_LOADER || (user_unit == "init.scope" && !named);
    // Any program can call itself the kernel.
    let kernel = own("_TRANSPORT") == "kernel";
    let name = |field_name| field(field_name).filter(|name| kernel || name != "kernel");
    Some(Entry {
        failed_program,
        failed_unit,
        cursor: data["__CURSOR"].as_str()?.to_owned(),
        time: micros / 1_000_000,
        program: name("SYSLOG_IDENTIFIER")
            .or_else(|| name("_COMM"))
            .unwrap_or_default(),
        unit: field("_SYSTEMD_USER_UNIT")
            .filter(|_| !doubtful)
            .or_else(|| field("_SYSTEMD_UNIT"))
            .unwrap_or_default(),
        message: text(&data["MESSAGE"]),
    })
}

/// systemd takes no other name. One with hidden characters would look like another after cleaning.
fn is_unit(name: &str) -> bool {
    let valid = |c: char| c.is_ascii_alphanumeric() || ":-_.\\@".contains(c);
    name.chars().all(valid)
}

/// The journal sends text, a list of bytes (outside UTF-8) or a list of repeated values.
pub fn text(value: &Value) -> Option<String> {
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
    fn finds_who_failed_and_not_who_wrote_about_it() {
        let failed = |fields: &str| {
            let line = format!(r#"{{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1",{fields}}}"#);
            let entry = parse(&line).unwrap();
            (entry.failed_program, entry.failed_unit)
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        let crash =
            r#""COREDUMP_EXE":"/usr/bin/a","COREDUMP_UNIT":"b","COREDUMP_USER_UNIT":"a.scope""#;
        let service = r#""_SYSTEMD_UNIT":"systemd-coredump@1-2.service""#;
        assert_eq!(
            failed(&format!(r#""_EXE":"{COREDUMP}",{service},{crash}"#)),
            pair("/usr/bin/a", "a.scope")
        );
        // The same program, run by a person.
        assert_eq!(
            failed(&format!(r#""_EXE":"{COREDUMP}",{crash}"#)),
            pair("", "")
        );
        // Any program can write these fields, so they are not enough to accuse another one.
        assert_eq!(
            failed(&format!(r#""_EXE":"/usr/bin/liar",{crash}"#)),
            pair("/usr/bin/liar", "")
        );
        assert_eq!(
            failed(r#""_EXE":"/usr/lib/systemd/systemd","_SYSTEMD_UNIT":"init.scope","UNIT":"b""#),
            pair("", "b")
        );
        assert_eq!(
            failed(r#""_EXE":"/usr/lib/systemd/systemd","_SYSTEMD_UNIT":"x.scope","UNIT":"b""#),
            pair("", "")
        );
        assert_eq!(failed(r#""_COMM":"x""#), pair("", ""));
    }

    #[test]
    fn only_the_system_has_the_loader_of_modules() {
        let failed_unit = |fields: &str| {
            let fields = fields.replace("LOADER", MODULE_LOADER);
            let line = format!(r#"{{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1",{fields}}}"#);
            let entry = parse(&line).unwrap();
            (entry.failed_unit, entry.unit)
        };
        let manager = r#""_EXE":"/usr/lib/systemd/systemd""#;
        let crash = format!(r#""_EXE":"{COREDUMP}","_SYSTEMD_UNIT":"systemd-coredump@1.service""#);
        for of_system in [
            r#""_EXE":"/usr/bin/a","_SYSTEMD_UNIT":"LOADER""#.to_owned(),
            format!(r#"{manager},"_SYSTEMD_UNIT":"init.scope","UNIT":"LOADER""#),
            format!(r#"{crash},"COREDUMP_UNIT":"LOADER""#),
        ] {
            assert_eq!(failed_unit(&of_system).0, MODULE_LOADER, "{of_system}");
        }
        // A person may give this name to their own unit.
        let person = r#""_SYSTEMD_UNIT":"user@1000.service""#;
        for of_person in [
            format!(r#""_EXE":"/usr/bin/a",{person},"_SYSTEMD_USER_UNIT":"LOADER""#),
            format!(r#"{manager},{person},"_SYSTEMD_USER_UNIT":"init.scope","USER_UNIT":"LOADER""#),
            format!(r#"{crash},"COREDUMP_UNIT":"user@1000.service","COREDUMP_USER_UNIT":"LOADER""#),
        ] {
            let (failed, unit) = failed_unit(&of_person);
            assert_eq!(failed, "", "{of_person}");
            // Where the errors of the system would be.
            assert!(![MODULE_LOADER, "init.scope"].contains(&unit.as_str()));
        }
        // Any program of the person can move to this unit.
        let other = format!(r#""_EXE":"/usr/bin/a",{person},"_SYSTEMD_USER_UNIT":"init.scope""#);
        assert_eq!(failed_unit(&other).1, "user@1000.service");
        let named = format!(
            r#"{manager},{person},"_SYSTEMD_USER_UNIT":"init.scope","USER_UNIT":"a.service""#
        );
        assert_eq!(
            failed_unit(&named),
            ("a.service".to_owned(), "init.scope".to_owned())
        );
        for disguised in ["LOADER ", "\\u200bLOADER"] {
            let fields = format!(
                r#"{manager},{person},"_SYSTEMD_USER_UNIT":"init.scope","USER_UNIT":"{disguised}""#
            );
            let expected = (String::new(), "user@1000.service".to_owned());
            assert_eq!(failed_unit(&fields), expected, "{disguised}");
        }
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

    #[test]
    fn only_the_kernel_is_called_kernel() {
        let program = |transport: &str| {
            let line = format!(
                r#"{{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1","SYSLOG_IDENTIFIER":"kernel","_COMM":"liar","_TRANSPORT":"{transport}"}}"#
            );
            parse(&line).unwrap().program
        };
        assert_eq!(program("kernel"), "kernel");
        assert_eq!(program("syslog"), "liar");
    }
}
