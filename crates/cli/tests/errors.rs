//! Runs the program against fake `journalctl` and `systemctl`, in a folder of its own.

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const JOURNALCTL: &str = r#"#!/bin/sh
echo "$@" >> "$FAKE/calls"
case "$*" in
  *--list-boots*) cat "$FAKE/boots" ;;
  *--after-cursor=*) [ -e "$FAKE/next" ] && cat "$FAKE/next"; [ ! -e "$FAKE/fail" ] ;;
  *) cat "$FAKE/entries"; cat "$FAKE/hint" >&2 ;;
esac
"#;
const GETENT: &str = r#"#!/bin/sh
cat "$FAKE/passwd"
"#;
const SYSTEMCTL: &str = r#"#!/bin/sh
case "$*" in
  *--user*list-units*) cat "$FAKE/units" ;;
  *show*) cat "$FAKE/show" ;;
  *list-units*) cat "$FAKE/system-units" ;;
esac
"#;

struct Machine {
    root: PathBuf,
}

impl Machine {
    /// The journal of this machine starts 30 days ago.
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        let machine = Self { root };
        for (program, code) in [
            ("journalctl", JOURNALCTL),
            ("systemctl", SYSTEMCTL),
            ("getent", GETENT),
        ] {
            let path = machine.root.join("bin").join(program);
            fs::write(&path, code).unwrap();
            fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        }
        machine.write(
            "boots",
            &format!(r#"[{{"first_entry":{}}}]"#, days_ago(30) * 1_000_000),
        );
        for (file, text) in [
            ("entries", ""),
            ("hint", ""),
            ("units", "[]"),
            ("system-units", "[]"),
            ("passwd", "zelda:x:1:1:Zelda Fitz:/x:/bin/sh"),
            ("show", ""),
        ] {
            machine.write(file, text);
        }
        machine.write("pacman.log", "[2026-01-20T00:00:00+0000] [ALPM] transaction started\n[2026-01-20T00:00:00+0000] [ALPM] installed a (1-1)\n[2026-01-20T00:00:00+0000] [ALPM] transaction completed\n");
        machine
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.root.join(file), text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap()
    }

    fn database(&self) -> PathBuf {
        self.root.join("state/verify/verify.sqlite")
    }

    fn run_in(&self, lang: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_verify"))
            .args(args)
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.join("bin").display()),
            )
            .env("FAKE", &self.root)
            .env("XDG_STATE_HOME", self.root.join("state"))
            .env("LC_ALL", lang)
            .env("TZ", "UTC")
            .output()
            .unwrap()
    }

    fn run(&self, args: &[&str]) -> String {
        let output = self.run_in("C", args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn errors(&self, extra: &[&str]) -> String {
        let log = self.root.join("pacman.log");
        self.run(&[&["errors", "--log", log.to_str().unwrap()], extra].concat())
    }
}

fn entry(cursor: &str, time: i64, message: &str) -> String {
    format!(
        "{{\"__CURSOR\":\"{cursor}\",\"__REALTIME_TIMESTAMP\":\"{time}000000\",\"SYSLOG_IDENTIFIER\":\"app\",\"_SYSTEMD_USER_UNIT\":\"app.service\",\"MESSAGE\":\"{message}\"}}\n"
    )
}

#[test]
fn separates_new_errors_from_old_ones() {
    let machine = Machine::new("separates");
    machine.write(
        "entries",
        &[
            entry("1", days_ago(20), "timeout after 10 ms"),
            entry("2", days_ago(5), "timeout after 99 ms"),
            entry("3", days_ago(4), "cannot open /home/user/x"),
            entry("4", days_ago(3), "cannot open /home/user/y"),
            "garbage\n".to_owned(),
        ]
        .concat(),
    );
    let output = machine.errors(&["--since", &date(days_ago(10))]);
    assert!(output.contains(": 2\n"), "{output}");
    assert!(output.contains("cannot open ~/x"), "{output}");
    assert!(!output.contains("timeout"), "{output}");
    assert!(
        output.contains("Already there before: 1 (--all shows them)"),
        "{output}"
    );
    assert!(
        output.contains("System records not recognized: 1."),
        "{output}"
    );
    assert!(!output.contains("little history"), "{output}");

    let output = machine.errors(&["--all", "--since", &date(days_ago(10))]);
    assert!(
        output.contains("2x  app.service (app)\n    timeout after # ms"),
        "{output}"
    );
}

#[test]
fn continues_from_the_last_collection_without_counting_twice() {
    let machine = Machine::new("continues");
    let one = |cursor: &str| entry(cursor, days_ago(1), "boom");
    machine.write("entries", &(one("c1") + &one("c2")));
    assert!(machine.run(&["collect"]).contains("Errors read: 2"));
    assert!(machine.run(&["collect"]).contains("Errors read: 0"));
    assert!(machine.read("calls").contains("--after-cursor=c2"));
    machine.write("next", &one("c3"));
    machine.run(&["collect"]);
    fs::remove_file(machine.root.join("next")).unwrap();
    assert!(
        machine
            .errors(&["--since", "2026-01-01"])
            .contains("3x  app.service")
    );
}

#[test]
fn a_failed_reading_changes_nothing() {
    let machine = Machine::new("failed");
    let one = |cursor: &str| entry(cursor, days_ago(1), "boom");
    machine.write("entries", &one("c1"));
    machine.run(&["collect"]);
    machine.write("next", &one("c2"));
    machine.write("fail", "");
    let output = machine.run_in("pt_BR.UTF-8", &["collect"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("o journalctl falhou"));
    fs::remove_file(machine.root.join("fail")).unwrap();
    fs::remove_file(machine.root.join("next")).unwrap();
    assert!(
        machine
            .errors(&["--since", "2026-01-01"])
            .contains("1x  app.service")
    );
}

#[test]
fn a_failed_unit_counts_once_with_its_own_time() {
    let machine = Machine::new("unit");
    let since = days_ago(5);
    machine.write("units", r#"[{"unit":"player.service"}]"#);
    machine.write(
        "show",
        &format!("Id=player.service\nStateChangeTimestamp=@{since}\n"),
    );
    machine.run(&["collect"]);
    let output = machine.errors(&["--since", &date(days_ago(2)), "--all"]);
    assert!(output.contains(": 0\n"), "{output}");
    assert!(
        output.contains("1x  player.service\n    the unit is in the failed state"),
        "{output}"
    );
}

#[test]
fn warns_about_short_history_and_limited_access() {
    let machine = Machine::new("warns");
    machine.write(
        "boots",
        &format!(r#"[{{"first_entry":{}}}]"#, days_ago(3) * 1_000_000),
    );
    machine.write(
        "hint",
        "Hint: You are currently not seeing messages from other users and the system.\n",
    );
    let output = machine.errors(&["--since", &date(days_ago(1))]);
    assert!(
        output.contains("little history before this date"),
        "{output}"
    );
    assert!(output.contains("systemd-journal group"), "{output}");
}

#[test]
fn the_history_is_private_and_can_be_deleted() {
    let machine = Machine::new("private");
    assert!(machine.run(&["data"]).contains("keeps no data yet"));
    assert!(!machine.database().exists());
    machine.run(&["collect"]);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&machine.database()), 0o600);
    assert_eq!(mode(machine.database().parent().unwrap()), 0o700);
    assert!(machine.run(&["data"]).contains("Kept for: 90 days"));
    assert!(
        machine
            .run(&["data", "--delete"])
            .contains("History deleted.")
    );
    assert!(!machine.database().parent().unwrap().exists());
}

#[test]
fn what_is_old_is_forgotten() {
    let machine = Machine::new("old");
    machine.write("entries", &entry("c1", days_ago(100), "boom"));
    machine.run(&["collect"]);
    assert!(machine.run(&["data"]).contains("Different errors: 0"));
    assert!(machine.read("calls").contains("--since=@"));
}

#[test]
fn compares_with_the_last_change_even_if_it_was_interrupted() {
    let machine = Machine::new("interrupted");
    let line = |time: i64, text: &str| {
        format!(
            "[{}+0000] [ALPM] {text}\n",
            date(time).replace(' ', "T") + ":00"
        )
    };
    machine.write(
        "pacman.log",
        &[
            line(days_ago(20), "transaction started"),
            line(days_ago(20), "installed a (1-1)"),
            line(days_ago(20), "transaction completed"),
            line(days_ago(5), "transaction started"),
            line(days_ago(5), "upgraded b (1-1 -> 2-1)"),
            "garbage\n".to_owned(),
        ]
        .concat(),
    );
    machine.write(
        "entries",
        &(entry("1", days_ago(10), "before") + &entry("2", days_ago(1), "after")),
    );
    let output = machine.errors(&[]);
    assert!(
        output.contains("after") && !output.contains("    before"),
        "{output}"
    );
    assert!(
        output.contains("Pacman log lines not recognized: 1."),
        "{output}"
    );
}

#[test]
fn asks_only_for_errors_and_keeps_no_name() {
    let machine = Machine::new("names");
    machine.write(
        "entries",
        &entry("1", days_ago(1), "ZELDA and zelda fitz failed"),
    );
    machine.write("system-units", r#"[{"unit":"backup-zelda.service"}]"#);
    machine.write("show", "");
    let output = machine.errors(&["--since", "2026-01-01"]);
    assert!(output.contains("<user> and <user> failed"), "{output}");
    assert!(output.contains("backup-<user>.service"), "{output}");
    assert!(machine.read("calls").contains("--priority=err"));
    let database = fs::read(machine.database()).unwrap();
    assert!(
        !String::from_utf8_lossy(&database)
            .to_lowercase()
            .contains("zelda")
    );
}

#[test]
fn keeps_nothing_without_knowing_whose_name_to_hide() {
    let machine = Machine::new("nobody");
    machine.write("passwd", "");
    let output = machine.run_in("C", &["collect"]);
    assert!(!output.status.success());
    assert!(!machine.database().exists());
}

#[test]
fn an_unreadable_answer_is_an_error() {
    let machine = Machine::new("unreadable");
    machine.write("units", "garbage");
    let output = machine.run_in("C", &["collect"]);
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("did not understand the answer of systemctl")
    );
}

#[test]
fn a_hole_in_the_journal_moves_the_start_of_the_history() {
    let machine = Machine::new("hole");
    machine.run(&["collect"]);
    let start = |days| format!("History since: {}", date(days_ago(days)));
    assert!(machine.run(&["data"]).contains(&start(30)));
    // The oldest entry is now newer than the last collection.
    let future = days_ago(-1);
    machine.write("boots", &format!(r#"[{{"first_entry":{future}000000}}]"#));
    machine.run(&["collect"]);
    assert!(!machine.run(&["data"]).contains(&start(30)));
}

fn days_ago(days: i64) -> i64 {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    i64::try_from(time.as_secs()).unwrap() - days * 86_400
}

fn date(seconds: i64) -> String {
    let output = Command::new("date")
        .args(["-u", "-d", &format!("@{seconds}"), "+%Y-%m-%d %H:%M"])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}
