use std::process::{Command, Output};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/pacman.log");

fn history(lang: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_verify"))
        .env("LC_ALL", lang)
        .arg("history")
        .args(args)
        .output()
        .expect("the program should run")
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

#[test]
fn lists_from_newest_to_oldest() {
    let output = history("C", &["--details", "--log", FIXTURE]);
    assert!(output.status.success());
    assert_eq!(
        text(output.stdout),
        "2026-07-17 14:43  reinstalled: 1  [incomplete]\n    \
         reinstalled  curl 8.21.0-1.1\n\
         2026-07-17 11:35  upgraded: 2\n    \
         upgraded     cdparanoia 10.2-9.1 -> 10.2-10.1\n    \
         upgraded     libnm 1.56.1-1 -> 1.56.1-2\n\
         \nShowing 2 of 2 transactions.\n\
         Log lines not recognized: 1.\n"
    );
}

#[test]
fn speaks_portuguese() {
    let output = history("pt_BR.UTF-8", &["--log", FIXTURE]);
    assert!(text(output.stdout).contains("Mostrando 2 de 2 transações."));
    let output = history("pt_BR.UTF-8", &["--help"]);
    assert!(text(output.stdout).contains("Lista as transações"));
}

#[test]
fn respects_the_limit() {
    let output = text(history("C", &["-n", "1", "--log", FIXTURE]).stdout);
    assert!(output.contains("reinstalled: 1"));
    assert!(!output.contains("upgraded: 2"));
    assert!(output.contains("Showing 1 of 2 transactions."));
}

#[test]
fn a_missing_log_fails_with_a_message() {
    let output = history("C", &["--log", "/does/not/exist.log"]);
    assert!(!output.status.success());
    assert!(text(output.stderr).contains("/does/not/exist.log"));
}
