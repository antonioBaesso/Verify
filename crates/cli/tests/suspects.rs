//! Suspects and report, from the logs to the screen, on a fake machine.

mod machine;

use std::fs;
use std::io::Write;
use std::process::{Output, Stdio};

use machine::{Machine, date, days_ago, entry};

const MINUTE: i64 = 60;

/// An error of `app.service` with other fields, such as `"_EXE":"/usr/bin/app"`.
fn entry_with(cursor: &str, time: i64, message: &str, fields: &str) -> String {
    entry(cursor, time, message).replacen('{', &format!("{{{fields},"), 1)
}

/// A log with one transaction, `days` days ago.
fn log(days: i64, changes: &[&str]) -> String {
    let time = date(days_ago(days)).replace(' ', "T") + ":00+0000";
    let all = [
        &["transaction started"],
        changes,
        &["transaction completed"],
    ]
    .concat();
    all.iter()
        .map(|text| format!("[{time}] [ALPM] {text}\n"))
        .collect()
}

/// `app` was upgraded 5 days ago, together with a library it needs, and the computer restarted a
/// day later.
fn upgraded(name: &str) -> Machine {
    let machine = Machine::new(name);
    let changes = [
        "upgraded other (1-1 -> 2-1)",
        "upgraded lib (1-1 -> 2-1)",
        "upgraded app (1-1 -> 2-1)",
    ];
    machine.write("pacman.log", &log(5, &changes));
    boots(&machine, &[days_ago(30), days_ago(4)]);
    machine.write(
        "owners",
        "/usr/bin/app is owned by app 2-1\n/usr/lib/systemd/user/app.service is owned by app 2-1\n",
    );
    machine.write(
        "installed",
        "Name : app\nProvides : None\nDepends On : lib.so=2-64\n\n\
         Name : lib\nProvides : lib.so=2-64\nDepends On : None\n\n\
         Name : other\nProvides : None\nDepends On : None\n",
    );
    machine
}

fn boots(machine: &Machine, times: &[i64]) {
    let boots: Vec<_> = times
        .iter()
        .enumerate()
        .map(|(id, time)| format!(r#"{{"boot_id":"{id}","first_entry":{time}000000}}"#))
        .collect();
    machine.write("boots", &format!("[{}]", boots.join(",")));
}

/// Answers the question of `report --copy`.
fn answer(machine: &Machine, session: &str, text: &str) -> Output {
    let log = machine.root.join("pacman.log");
    let mut child = machine
        .command("C", &["report", "--copy", "--log", log.to_str().unwrap()])
        .env("WAYLAND_DISPLAY", session)
        .env("DISPLAY", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    child.wait_with_output().unwrap()
}

fn report(machine: &Machine) -> String {
    let log = machine.root.join("pacman.log");
    machine.run(&["report", "--log", log.to_str().unwrap()])
}

#[test]
fn points_at_the_package_of_the_program_and_says_why() {
    let machine = upgraded("points");
    let time = days_ago(4) + 3 * MINUTE;
    let fields = r#""_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", time, "boom", fields));
    let output = machine.errors(&[]);
    let expected = "    boom
    Suspects:
      app 1-1 -> 2-1 (upgraded, high confidence)
        - the program that failed belongs to this package
        - the error first appeared 3 min after the computer started with the change
      lib 1-1 -> 2-1 (upgraded, medium confidence)
        - what failed belongs to app, which depends on it
        - the error first appeared 3 min after the computer started with the change
";
    assert!(output.contains(expected), "{output}");
    assert!(!output.contains("other"), "{output}");
}

#[test]
fn finds_the_package_of_a_failed_unit() {
    let machine = upgraded("failed-unit");
    machine.write("units", r#"[{"unit":"app.service"}]"#);
    let failed = days_ago(3);
    machine.write(
        "show",
        &format!("Id=app.service\nStateChangeTimestamp=@{failed}\n"),
    );
    machine.write(
        "user-details",
        "Names=app.service\nType=simple\nFragmentPath=/usr/lib/systemd/user/app.service\n\
         ExecStart={ path=/usr/bin/app ; argv[]=/usr/bin/app }\n",
    );
    let output = machine.errors(&[]);
    assert!(
        output.contains("app 1-1 -> 2-1 (upgraded, medium confidence)"),
        "{output}"
    );
    assert!(output.contains("the unit that failed belongs"), "{output}");
}

#[test]
fn a_crash_accuses_the_program_that_crashed() {
    let machine = upgraded("crash");
    let fields = r#""_EXE":"/usr/lib/systemd/systemd-coredump","_SYSTEMD_UNIT":"systemd-coredump@1-2.service","COREDUMP_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", days_ago(3), "dumped", fields));
    let output = machine.errors(&[]);
    assert!(output.contains("app 1-1 -> 2-1"), "{output}");
}

#[test]
fn makes_up_no_suspect() {
    let machine = upgraded("no-suspect");
    let entries = [
        // A program no package owns, one that is not known and one from a Flatpak.
        entry_with("1", days_ago(3), "one", r#""_EXE":"/usr/bin/mine""#),
        entry("2", days_ago(3), "two"),
        entry_with("3", days_ago(3), "three", r#""_EXE":"/usr/bin/app""#)
            .replace("app.service", "app-flatpak-org.x-1.scope"),
    ];
    machine.write("entries", &entries.concat());
    let output = machine.errors(&[]);
    assert_eq!(output.matches("No clear suspect").count(), 3, "{output}");
    assert!(!output.contains("Suspects:"), "{output}");

    // The program is known, but nothing related to it changed.
    machine.write("pacman.log", &log(5, &["installed other (1-1)"]));
    machine.run(&["data", "--delete"]);
    let fields = r#""_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", days_ago(3), "one", fields));
    let output = machine.errors(&[]);
    assert!(output.contains("No clear suspect"), "{output}");
}

#[test]
fn a_new_kernel_is_a_suspect_only_after_the_computer_restarts() {
    let machine = Machine::new("kernel");
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let release = release.trim();
    let owner = format!("/usr/lib/modules/{release}/vmlinuz is owned by linux 2-1\n");
    machine.write("owners", &owner);
    machine.write("pacman.log", &log(5, &["upgraded linux (1-1 -> 2-1)"]));
    let line = entry("1", days_ago(2), "gpu hang")
        .replace("\"_SYSTEMD_USER_UNIT\":\"app.service\",", "")
        .replace("\"app\"", "\"kernel\",\"_TRANSPORT\":\"kernel\"");
    machine.write("entries", &line);

    boots(&machine, &[days_ago(30)]);
    let output = machine.errors(&[]);
    assert!(output.contains("No clear suspect"), "{output}");

    boots(&machine, &[days_ago(30), days_ago(2) - MINUTE]);
    let output = machine.errors(&[]);
    assert!(
        output.contains("linux 1-1 -> 2-1 (upgraded, high confidence)"),
        "{output}"
    );
}

#[test]
fn the_report_hides_who_the_person_is_and_what_could_run_in_a_forum() {
    let machine = upgraded("report");
    let message = "zelda at 192.0.2.1 in /home/user/x ``` @everyone <img>";
    let fields = r#""_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", days_ago(3), message, fields));
    let output = report(&machine);
    assert!(!output.to_lowercase().contains("zelda"), "{output}");
    assert!(!output.contains("192.0.2.1"), "{output}");
    let fenced =
        "````text\napp.service (app)\n<user> at #.#.#.# in ~/x ``` @everyone <img>\n````\n";
    assert!(output.contains(fenced), "{output}");
    assert!(output.contains("- Packages: upgraded: 3\n"), "{output}");
    assert!(
        output.contains("- `app` `1-1 -> 2-1` (upgraded, medium confidence)\n  - the program"),
        "{output}"
    );
    assert!(output.contains("A suspect is not proof"), "{output}");
}

#[test]
fn the_report_hides_the_person_in_the_name_of_a_package() {
    let machine = upgraded("own-package");
    machine.write("owners", "/usr/bin/app is owned by zelda-app 2-1\n");
    machine.write("pacman.log", &log(5, &["upgraded zelda-app (1-1 -> 2-1)"]));
    let fields = r#""_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", days_ago(3), "boom", fields));
    let output = report(&machine);
    assert!(output.contains("- `<user>-app` `1-1 -> 2-1`"), "{output}");
}

#[test]
fn copies_only_what_was_shown_and_only_after_a_yes() {
    let machine = upgraded("copy");
    let copied = machine.root.join("clipboard");
    for no in ["", "\n", "n\n", "yellow\n"] {
        let output = answer(&machine, "wayland-0", no);
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Nothing was copied."));
        assert!(!copied.exists());
    }
    let output = answer(&machine, "wayland-0", "y\n");
    assert!(String::from_utf8_lossy(&output.stderr).contains("Read it before sharing"));
    let text = fs::read_to_string(&copied).unwrap();
    assert_eq!(text.as_bytes(), output.stdout);
    // The output is not a terminal here, so the preview also goes where the question is.
    assert!(String::from_utf8_lossy(&output.stderr).contains(&text));

    let output = answer(&machine, "", "y\n");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("wl-clipboard"));
}

#[test]
fn speaks_portuguese() {
    let machine = upgraded("portuguese");
    let fields = r#""_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", days_ago(3), "boom", fields));
    let log = machine.root.join("pacman.log");
    let args = ["report", "--log", log.to_str().unwrap()];
    let output = machine.run_in("pt_BR.UTF-8", &args);
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("## Relatório do Verify"), "{output}");
    assert!(output.contains("(atualizado, confiança média)"), "{output}");
}

#[test]
fn what_flatpak_depends_on_is_not_a_suspect_for_its_programs() {
    let machine = upgraded("launcher");
    machine.write("units", r#"[{"unit":"app.service"}]"#);
    machine.write(
        "user-details",
        "Names=app.service\nExecStart={ path=/usr/bin/flatpak ; argv[]=flatpak run org.x }\n",
    );
    machine.write("owners", "/usr/bin/flatpak is owned by flatpak 1-1\n");
    machine.write(
        "installed",
        "Name : flatpak\nProvides : None\nDepends On : lib\n\n\
         Name : lib\nProvides : None\nDepends On : None\n",
    );
    let output = machine.errors(&[]);
    assert!(output.contains("No clear suspect"), "{output}");
}

#[test]
fn hiding_a_name_does_not_hide_the_suspect() {
    let machine = upgraded("hidden-name");
    let owner = "/usr/bin/zelda-app is owned by app 2-1\n";
    machine.write("owners", owner);
    let fields = r#""_EXE":"/usr/bin/zelda-app""#;
    machine.write("entries", &entry_with("1", days_ago(3), "boom", fields));
    let output = machine.errors(&[]);
    assert!(output.contains("app 1-1 -> 2-1"), "{output}");
    let database = fs::read(machine.database()).unwrap();
    assert!(!String::from_utf8_lossy(&database).contains("zelda"));
}

#[test]
fn errors_still_appear_when_the_suspects_cannot_be_found() {
    let machine = upgraded("no-pacman");
    let fields = r#""_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", days_ago(3), "boom", fields));
    machine.write("installed", "");
    for output in [machine.errors(&[]), report(&machine)] {
        assert!(output.contains("boom"), "{output}");
        assert!(output.contains("could not look for suspects"), "{output}");
        assert!(!output.contains("No clear suspect"), "{output}");
    }
}

#[test]
fn an_answer_that_makes_no_sense_is_reported() {
    let machine = upgraded("unread");
    let fields = r#""_EXE":"/usr/bin/app""#;
    machine.write("entries", &entry_with("1", days_ago(3), "boom", fields));
    let installed = machine.read("installed") + "\nnoise\n";
    machine.write("installed", &installed);
    let output = machine.errors(&[]);
    assert!(output.contains("a suspect may be missing: 1."), "{output}");
}

#[test]
fn a_kernel_installed_before_the_last_change_is_still_a_suspect() {
    let machine = Machine::new("earlier-kernel");
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let owner = format!(
        "/usr/lib/modules/{}/vmlinuz is owned by linux 2-1\n",
        release.trim()
    );
    machine.write("owners", &owner);
    let changes = log(5, &["upgraded linux (1-1 -> 2-1)"]) + &log(4, &["installed htop (1-1)"]);
    machine.write("pacman.log", &changes);
    boots(&machine, &[days_ago(30), days_ago(2) - MINUTE]);
    let line = entry("1", days_ago(2), "gpu hang")
        .replace("\"_SYSTEMD_USER_UNIT\":\"app.service\",", "")
        .replace("\"app\"", "\"kernel\",\"_TRANSPORT\":\"kernel\"");
    machine.write("entries", &line);
    let output = machine.errors(&[]);
    assert!(output.contains("linux 1-1 -> 2-1"), "{output}");
    assert!(output.contains("it changed earlier, on "), "{output}");
}

#[test]
fn the_report_hides_the_person_and_the_machine_everywhere() {
    let machine = upgraded("everywhere");
    let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
    let host = host.trim();
    machine.write("owners", "/usr/bin/app is owned by zelda-app 2-1\n");
    let version = "2.zelda![x](y)-1";
    let change = format!("upgraded zelda-app (1-1 -> {version})");
    machine.write("pacman.log", &log(5, &[&change]));
    let message = format!("at {host} from 2001:db8::1");
    let fields = r#""_EXE":"/usr/bin/app""#;
    let line = entry_with("1", days_ago(3), &message, fields)
        .replace("app.service", "tunnel-2001:db8::1-zelda.service")
        .replace("\"app\"", "\"sync-2001:db8::1\"");
    machine.write("entries", &line);
    let output = report(&machine);
    assert!(
        output.contains("- `<user>-app` `1-1 -> 2.<user>![x](y)-1`"),
        "{output}"
    );
    assert!(
        !output.contains("zelda") && !output.contains("db8"),
        "{output}"
    );
    if host.len() > 1 && host != "localhost" {
        assert!(output.contains("at <host> from #"), "{output}");
    }
}

#[test]
fn a_unit_systemd_refuses_does_not_spoil_the_others() {
    let machine = upgraded("refused");
    machine.write(
        "user-details",
        "Names=app.service\nFragmentPath=/usr/lib/systemd/user/app.service\n",
    );
    let bad = entry("2", days_ago(3), "bad").replace("app.service", "refused.service");
    machine.write("entries", &(entry("1", days_ago(3), "boom") + &bad));
    let output = machine.errors(&[]);
    assert!(output.contains("the unit that failed belongs"), "{output}");
    assert!(output.contains("a suspect may be missing: 1."), "{output}");
}

#[test]
fn a_computer_on_for_months_still_has_a_suspect_for_the_kernel() {
    let machine = Machine::new("long-uptime");
    let all = log(120, &["installed linux (1-1)"]) + &log(5, &["installed other (1-1)"]);
    machine.write("pacman.log", &all);
    boots(&machine, &[days_ago(100)]);
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let image = format!("/usr/lib/modules/{}/vmlinuz", release.trim());
    machine.write("owners", &format!("{image} is owned by linux 1-1\n"));
    let fields = r#""_TRANSPORT":"kernel""#;
    let boom = entry_with("1", days_ago(1), "boom", fields);
    machine.write(
        "entries",
        &boom
            .replace("app.service", "")
            .replace("\"app\"", "\"kernel\""),
    );
    let since = date(days_ago(130));
    let output = machine.errors(&["--since", &since]);
    assert!(output.contains("linux 1-1 (installed"), "{output}");
}

/// The journal of a computer that stays on for long loses the start of its only boot.
#[test]
fn a_journal_that_lost_its_beginning_creates_no_restart() {
    let machine = Machine::new("suspects-rotated");
    let day = machine::date(days_ago(5)).replace(' ', "T");
    machine.write(
        "pacman.log",
        &format!("[{day}:00+0000] [ALPM] transaction started\n[{day}:00+0000] [ALPM] installed a (1-1)\n[{day}:00+0000] [ALPM] transaction completed\n"),
    );
    machine.write("owners", "/usr/bin/a is owned by a 1-1\n");
    let fields = r#"{"_EXE":"/usr/bin/a","#;
    let error = entry("1", days_ago(4) + 60, "boom").replacen('{', fields, 1);
    machine.write("entries", &error);
    let boot = |start| format!(r#"[{{"boot_id":"a1","first_entry":{start}000000}}]"#);
    machine.write("boots", &boot(days_ago(30)));
    let before = machine.errors(&[]);
    assert!(before.contains("belongs to this package"), "{before}");
    machine.write("boots", &boot(days_ago(4)));
    machine.write("kernel", "");
    machine.write("entries", "");
    let after = machine.errors(&[]);
    assert!(after.contains("medium confidence"), "{after}");
    assert!(!after.contains("computer started"), "{after}");
    // The same if it was never seen whole.
    fs::remove_file(machine.database()).unwrap();
    machine.write("entries", &error);
    let first = machine.errors(&[]);
    assert!(first.contains("medium confidence"), "{first}");
    assert!(!first.contains("computer started"), "{first}");
}

#[test]
fn says_when_the_last_change_is_in_the_future() {
    let machine = Machine::new("suspects-future");
    let day = machine::date(days_ago(-2)).replace(' ', "T");
    machine.write(
        "pacman.log",
        &format!("[{day}:00+0000] [ALPM] transaction started\n[{day}:00+0000] [ALPM] installed a (1-1)\n[{day}:00+0000] [ALPM] transaction completed\n"),
    );
    machine.write("entries", &entry("1", days_ago(1), "boom"));
    let text = machine.errors(&[]);
    assert!(text.contains("the clock was ahead"), "{text}");
}

/// Nobody cleaned what a program of the system says about its own problem.
#[test]
fn a_report_leaves_out_the_words_of_a_program_that_failed() {
    let machine = Machine::new("report-failure");
    machine.write("entries", &entry("1", days_ago(1), "boom"));
    let pacman = machine.root.join("bin/pacman");
    fs::write(
        &pacman,
        "#!/bin/sh\necho 'error: zelda may not' >&2\nexit 1\n",
    )
    .unwrap();
    let log = machine.root.join("pacman.log");
    let report = machine.run(&["report", "--log", log.to_str().unwrap()]);
    assert!(
        report.contains("could not look for suspects: pacman failed."),
        "{report}"
    );
    assert!(!report.contains("zelda"), "{report}");
    assert!(machine.errors(&[]).contains("zelda may not"));
}

/// The messages are the ones of a real Arch with a damaged module.
#[test]
fn a_module_that_did_not_load_points_at_the_new_kernel() {
    let machine = Machine::new("module");
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let image = format!("/usr/lib/modules/{}/vmlinuz", release.trim());
    machine.write("owners", &format!("{image} is owned by linux 2-1\n"));
    let changes = ["upgraded linux (1-1 -> 2-1)", "upgraded nano (1-1 -> 2-1)"];
    machine.write("pacman.log", &log(5, &changes));
    let time = days_ago(2);
    let loader = "systemd-modules-load.service";
    let entries = [
        entry(
            "1",
            time,
            "Failed to insert module 'pcspkr': Key was rejected by service",
        )
        .replace(
            "\"_SYSTEMD_USER_UNIT\":\"app.service\"",
            &format!("\"_SYSTEMD_UNIT\":\"{loader}\""),
        ),
        entry_with(
            "2",
            time,
            "Failed to start Load Kernel Modules.",
            &format!("\"_EXE\":\"/usr/lib/systemd/systemd\",\"UNIT\":\"{loader}\""),
        )
        .replace(
            "\"_SYSTEMD_USER_UNIT\":\"app.service\"",
            "\"_SYSTEMD_UNIT\":\"init.scope\"",
        ),
    ];
    machine.write("entries", &entries.concat());

    boots(&machine, &[days_ago(30)]);
    let output = machine.errors(&[]);
    assert_eq!(output.matches("No clear suspect").count(), 2, "{output}");

    boots(&machine, &[days_ago(30), time - MINUTE]);
    let output = machine.errors(&[]);
    let suspect = "linux 1-1 -> 2-1 (upgraded, medium confidence)
        - what failed loads modules of the kernel, and this is the one running
        - the error first appeared 1 min after the computer started with the change
";
    assert_eq!(output.matches(suspect).count(), 2, "{output}");
    assert!(!output.contains("nano"), "{output}");
}

/// The clock was days ahead in one start, and right in the next.
#[test]
fn a_clock_that_went_back_does_not_hide_the_new_kernel() {
    let machine = Machine::new("clock-back");
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let image = format!("/usr/lib/modules/{}/vmlinuz", release.trim());
    machine.write("owners", &format!("{image} is owned by linux 2-1\n"));
    machine.write("pacman.log", &log(5, &["upgraded linux (1-1 -> 2-1)"]));
    let line = entry("1", days_ago(2), "gpu hang")
        .replace("\"_SYSTEMD_USER_UNIT\":\"app.service\",", "")
        .replace("\"app\"", "\"kernel\",\"_TRANSPORT\":\"kernel\"");
    machine.write("entries", &line);
    // It was already kept with the wrong time, as if the computer had started after the error.
    boots(&machine, &[days_ago(30), days_ago(1)]);
    let output = machine.errors(&[]);
    assert!(output.contains("No clear suspect"), "{output}");

    let right = days_ago(2) - MINUTE;
    boots(&machine, &[days_ago(30), days_ago(1), right]);
    let found = |output: &str| {
        assert!(
            output.contains("linux 1-1 -> 2-1 (upgraded, medium"),
            "{output}"
        );
        // It may have started for the first time in the one with the wrong clock.
        assert!(!output.contains("computer started"), "{output}");
    };
    found(&machine.errors(&[]));

    // The wrong time does not come back when the journal forgets that start.
    let all = format!(r#"[{{"boot_id":"2","first_entry":{right}000000}}]"#);
    machine.write("boots", &all);
    let output = machine.errors(&[]);
    assert!(output.contains("linux 1-1 -> 2-1"), "{output}");
}

/// The clock of the current start was behind or ahead, and is right now.
#[test]
fn a_wrong_clock_in_the_current_start_does_not_hide_the_new_kernel() {
    let machine = Machine::new("clock-current");
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let image = format!("/usr/lib/modules/{}/vmlinuz", release.trim());
    machine.write("owners", &format!("{image} is owned by linux 2-1\n"));
    machine.write("pacman.log", &log(5, &["upgraded linux (1-1 -> 2-1)"]));
    let line = entry("1", days_ago(0) - 10 * MINUTE, "gpu hang")
        .replace("\"_SYSTEMD_USER_UNIT\":\"app.service\",", "")
        .replace("\"app\"", "\"kernel\",\"_TRANSPORT\":\"kernel\"");
    machine.write("entries", &line);
    for wrong in [days_ago(40), days_ago(0) + 180 * MINUTE] {
        let boot = |id, first, last| {
            format!(r#"{{"boot_id":"{id}","first_entry":{first}000000,"last_entry":{last}000000}}"#)
        };
        let all = [
            boot(0, days_ago(30), days_ago(20)),
            boot(1, days_ago(19), days_ago(4)),
            boot(2, wrong, days_ago(0)),
        ];
        machine.write("boots", &format!("[{}]", all.join(",")));
        let output = machine.errors(&[]);
        assert!(output.contains("linux 1-1 -> 2-1"), "{output}");
        assert!(!output.contains("computer started"), "{output}");
        assert!(
            output.contains("clock was or may have been wrong: 1."),
            "{output}"
        );
        // The wrong time is not kept.
        let data = machine.run(&["data"]);
        assert!(data.contains("Starts of the computer: 2"), "{data}");
    }
}

#[test]
fn the_failed_loader_of_modules_also_points_at_the_new_kernel() {
    let loader = "systemd-modules-load.service";
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let image = format!("/usr/lib/modules/{}/vmlinuz", release.trim());
    for (list, suspects) in [("system-units", 1), ("units", 0)] {
        let machine = Machine::new(&format!("loader-{list}"));
        machine.write("owners", &format!("{image} is owned by linux 2-1\n"));
        machine.write("pacman.log", &log(5, &["upgraded linux (1-1 -> 2-1)"]));
        boots(&machine, &[days_ago(30), days_ago(2) - MINUTE]);
        machine.write(list, &format!(r#"[{{"unit":"{loader}"}}]"#));
        let failed = days_ago(2);
        machine.write(
            "show",
            &format!("Id={loader}\nStateChangeTimestamp=@{failed}\n"),
        );
        let output = machine.errors(&[]);
        let text = [
            "of the system, is in the failed state",
            "the unit is in the failed state",
        ];
        assert!(output.contains(text[suspects]), "{output}");
        // The person may give this name to their own unit.
        assert_eq!(
            output.matches("linux 1-1 -> 2-1").count(),
            suspects,
            "{output}"
        );
    }
}

/// The time of a wrong start passes while the computer is still on.
#[test]
fn a_start_that_was_ahead_stays_wrong_when_its_time_comes() {
    let machine = Machine::new("clock-passes");
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let image = format!("/usr/lib/modules/{}/vmlinuz", release.trim());
    machine.write("owners", &format!("{image} is owned by linux 2-1\n"));
    machine.write("pacman.log", &log(5, &["upgraded linux (1-1 -> 2-1)"]));
    let line = entry("1", days_ago(0) - 10 * MINUTE, "gpu hang")
        .replace("\"_SYSTEMD_USER_UNIT\":\"app.service\",", "")
        .replace("\"app\"", "\"kernel\",\"_TRANSPORT\":\"kernel\"");
    machine.write("entries", &line);
    let start = days_ago(0) + 3;
    let boot = |id, first, last| {
        format!(r#"{{"boot_id":"{id}","first_entry":{first}000000,"last_entry":{last}000000}}"#)
    };
    let all = [
        boot(0, days_ago(30), days_ago(4)),
        boot(1, start, days_ago(0)),
    ];
    machine.write("boots", &format!("[{}]", all.join(",")));
    machine.errors(&[]);
    while days_ago(0) <= start {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let output = machine.errors(&[]);
    assert!(output.contains("linux 1-1 -> 2-1"), "{output}");
    let data = machine.run(&["data"]);
    assert!(data.contains("Starts of the computer: 1"), "{data}");
}

/// The clock went back after a quick restart, and only two starts are known to compare.
#[test]
fn a_restart_right_after_the_upgrade_with_the_clock_behind() {
    let machine = Machine::new("clock-quick");
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let image = format!("/usr/lib/modules/{}/vmlinuz", release.trim());
    machine.write("owners", &format!("{image} is owned by linux 2-1\n"));
    machine.write("pacman.log", &log(5, &["upgraded linux (1-1 -> 2-1)"]));
    let boot = |id, first, last| {
        format!(r#"{{"boot_id":"{id}","first_entry":{first}000000,"last_entry":{last}000000}}"#)
    };
    let all = [
        boot(0, days_ago(6), days_ago(4)),
        boot(1, days_ago(7), days_ago(0)),
    ];
    machine.write("boots", &format!("[{}]", all.join(",")));
    // The first one may come from the kernel before.
    for (time, suspects) in [(days_ago(4) - MINUTE, 0), (days_ago(3), 1)] {
        let line = entry("1", time, "gpu hang")
            .replace("\"_SYSTEMD_USER_UNIT\":\"app.service\",", "")
            .replace("\"app\"", "\"kernel\",\"_TRANSPORT\":\"kernel\"");
        machine.write("entries", &line);
        machine.run(&["data", "--delete"]);
        let output = machine.errors(&[]);
        assert_eq!(
            output.matches("linux 1-1 -> 2-1").count(),
            suspects,
            "{output}"
        );
    }
}
