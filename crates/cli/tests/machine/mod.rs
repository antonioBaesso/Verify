//! A fake machine: `journalctl`, `systemctl` and others answer what the test wrote.

// Each test file uses a part of it.
#![allow(dead_code)]

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The window tests use the same machine, but not this program.
const PROGRAM: Option<&str> = option_env!("CARGO_BIN_EXE_verify");

const JOURNALCTL: &str = r#"#!/bin/sh
echo "$@" >> "$FAKE/calls"
case "$*" in
  *--list-boots*) cat "$FAKE/boots" ;;
  *--grep=*) cat "$FAKE/kernel" ;;
  *--after-cursor=*) [ -e "$FAKE/next" ] && cat "$FAKE/next"; [ ! -e "$FAKE/fail" ] ;;
  *) cat "$FAKE/entries"; cat "$FAKE/hint" >&2 ;;
esac
"#;
const GETENT: &str = r#"#!/bin/sh
cat "$FAKE/passwd"
"#;
const PACMAN: &str = r#"#!/bin/sh
case "$1" in
  -Qi) cat "$FAKE/installed" ;;
  -Qo) shift 2; code=0
    for path; do
      grep -F "$path is owned by " "$FAKE/owners" || { echo "error: No package owns $path" >&2; code=1; }
    done; exit $code ;;
esac
"#;
const WL_COPY: &str = r#"#!/bin/sh
cat > "$FAKE/clipboard"
"#;
const SYSTEMCTL: &str = r#"#!/bin/sh
case "$*" in
  *is-enabled*) echo enabled ;;
  *--user*list-units*) cat "$FAKE/units" ;;
  *FragmentPath*refused.service*) echo "Unit name is not valid" >&2; exit 1 ;;
  *--system*FragmentPath*) cat "$FAKE/details" ;;
  *--user*FragmentPath*) cat "$FAKE/user-details" ;;
  *show*) cat "$FAKE/show" ;;
  *list-units*) cat "$FAKE/system-units" ;;
esac
"#;

pub struct Machine {
    pub root: PathBuf,
}

impl Machine {
    /// The journal of this machine starts 30 days ago.
    pub fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        let machine = Self { root };
        for (program, code) in [
            ("journalctl", JOURNALCTL),
            ("systemctl", SYSTEMCTL),
            ("getent", GETENT),
            ("pacman", PACMAN),
            ("wl-copy", WL_COPY),
        ] {
            let path = machine.root.join("bin").join(program);
            fs::write(&path, code).unwrap();
            fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        }
        machine.write(
            "boots",
            &format!(
                r#"[{{"boot_id":"0","first_entry":{}}}]"#,
                days_ago(30) * 1_000_000
            ),
        );
        for (file, text) in [
            ("entries", ""),
            ("hint", ""),
            ("kernel", r#"{"MESSAGE":"Linux version 7.4.0 (a@b)"}"#),
            ("units", "[]"),
            ("system-units", "[]"),
            ("passwd", "zelda:x:1:1:Zelda Fitz:/x:/bin/sh"),
            ("show", ""),
            ("details", ""),
            ("user-details", ""),
            ("owners", ""),
            (
                "installed",
                "Name : a\nProvides : None\nDepends On : None\n",
            ),
        ] {
            machine.write(file, text);
        }
        machine.write("pacman.log", "[2026-01-20T00:00:00+0000] [ALPM] transaction started\n[2026-01-20T00:00:00+0000] [ALPM] installed a (1-1)\n[2026-01-20T00:00:00+0000] [ALPM] transaction completed\n");
        machine
    }

    pub fn write(&self, file: &str, text: &str) {
        fs::write(self.root.join(file), text).unwrap();
    }

    pub fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap()
    }

    pub fn database(&self) -> PathBuf {
        self.root.join("state/verify/verify.sqlite")
    }

    pub fn command(&self, lang: &str, args: &[&str]) -> Command {
        let mut command = Command::new(PROGRAM.expect("only the CLI tests run it"));
        command
            .args(args)
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.join("bin").display()),
            )
            .env("FAKE", &self.root)
            .env("XDG_STATE_HOME", self.root.join("state"))
            .env("LC_ALL", lang)
            .env("TZ", "UTC");
        command
    }

    pub fn run_in(&self, lang: &str, args: &[&str]) -> Output {
        self.command(lang, args).output().unwrap()
    }

    pub fn run(&self, args: &[&str]) -> String {
        let output = self.run_in("C", args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn errors(&self, extra: &[&str]) -> String {
        let log = self.root.join("pacman.log");
        self.run(&[&["errors", "--log", log.to_str().unwrap()], extra].concat())
    }
}

pub fn entry(cursor: &str, time: i64, message: &str) -> String {
    format!(
        "{{\"__CURSOR\":\"{cursor}\",\"__REALTIME_TIMESTAMP\":\"{time}000000\",\"SYSLOG_IDENTIFIER\":\"app\",\"_SYSTEMD_USER_UNIT\":\"app.service\",\"MESSAGE\":\"{message}\"}}\n"
    )
}

pub fn days_ago(days: i64) -> i64 {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    i64::try_from(time.as_secs()).unwrap() - days * 86_400
}

pub fn date(seconds: i64) -> String {
    let output = Command::new("date")
        .args(["-u", "-d", &format!("@{seconds}"), "+%Y-%m-%d %H:%M"])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}
