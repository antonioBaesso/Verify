//! Removes personal data and changing values from texts that come from the system.
//!
//! One step serves two goals: equal messages become one, and what is kept does not identify the
//! person or the machine. It only recognizes known formats.

use crate::values::{mask_ipv4, mask_ipv6, mask_values};

const MAX_CHARS: usize = 300;
const MAX_NAME: usize = 100;
const MAX_PATH: usize = 1000;
/// Longer input is cut before any work, so a crafted text cannot make it slow.
const MAX_INPUT: usize = 2000;
const UNIT_KINDS: [&str; 7] = [
    ".service", ".scope", ".socket", ".timer", ".mount", ".slice", ".target",
];

pub struct Redactor {
    names: Vec<(Vec<char>, &'static str)>,
    /// What each marker stands for: the first name given for it, which is the user name.
    originals: Vec<(&'static str, String)>,
}

impl Redactor {
    /// `people` are the user name and the full name; `host` is the name of the machine.
    pub fn new(people: &[String], host: &str) -> Self {
        let people = people.iter().map(|name| (name.as_str(), "<user>"));
        let mut names: Vec<(Vec<char>, _)> = people
            .chain([(host, "<host>")])
            .map(|(name, marker)| (name.trim(), marker))
            // Replacing "root" or a single letter would only spoil the messages.
            .filter(|(name, _)| name.chars().count() > 1 && !["root", "localhost"].contains(name))
            .map(|(name, marker)| (name.chars().collect(), marker))
            .collect();
        let mut originals: Vec<(&'static str, String)> = Vec::new();
        for (name, marker) in &names {
            if !originals.iter().any(|(known, _)| known == marker) {
                originals.push((*marker, name.iter().collect()));
            }
        }
        // Longest first: replacing "ana" in "ana souza" would leave the surname behind.
        names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        Self { names, originals }
    }

    /// Sums up a message: only its first line with text, without changing values.
    pub fn message(&self, text: &str) -> String {
        let line = text
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        let clean = self.replace_names(&mask_home(&visible(&shorten(line))));
        let words: Vec<_> = clean.split_whitespace().map(mask_word).collect();
        words.join(" ").chars().take(MAX_CHARS).collect()
    }

    /// Cleans the path of a file.
    pub fn path(&self, text: &str) -> String {
        let clean = mask_email(&self.clean_line(text));
        clean.chars().take(MAX_PATH).collect()
    }

    /// Puts the names back, to ask the system about something that was kept without them.
    pub fn restore(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for (marker, name) in &self.originals {
            text = text.replace(marker, name);
        }
        text
    }

    fn clean_line(&self, text: &str) -> String {
        let visible = visible(&shorten(text));
        // Many spaces could push the rest of the line out of sight.
        let one_line = visible.split_whitespace().collect::<Vec<_>>().join(" ");
        let clean = self.replace_names(&mask_home(&one_line));
        mask_ipv4(&mask_ipv6(&clean))
    }

    /// Cleans the name of a program or unit, keeping the numbers that tell it apart.
    pub fn name(&self, text: &str) -> String {
        let clean = self.clean_line(text);
        let kind = UNIT_KINDS
            .iter()
            .find(|kind| clean.ends_with(**kind))
            .copied()
            .unwrap_or("");
        let base = &clean[..clean.len() - kind.len()];
        let masked = match base.split_once('@') {
            _ if kind.is_empty() => mask_email(base),
            // An instance may carry an account, a UUID or a UID.
            Some((unit, instance)) => format!("{unit}@{}", mask_values(&mask_email(instance))),
            // systemd makes up a new name each time for these.
            None if base.starts_with("run-") => "run-#".to_owned(),
            None if kind == ".scope" => mask_values(base),
            None => base.to_owned(),
        };
        masked.chars().take(MAX_NAME).chain(kind.chars()).collect()
    }

    /// Hides only the names, for texts such as the version of a package.
    pub fn replace_names(&self, text: &str) -> String {
        self.names
            .iter()
            .fold(text.to_owned(), |text, (name, marker)| {
                replace_word(&text, name, marker)
            })
    }
}

/// Cuts long input, without leaving half a name or address at the end.
fn shorten(text: &str) -> String {
    if text.chars().nth(MAX_INPUT).is_none() {
        return text.to_owned();
    }
    let cut: String = text.chars().take(MAX_INPUT).collect();
    cut.trim_end_matches(char::is_alphanumeric).to_owned() + "…"
}

/// Replaces characters that drive the terminal or mislead the reader with spaces.
fn visible(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
                | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
                | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
    };
    text.chars()
        .map(|c| if hidden(c) { ' ' } else { c })
        .collect()
}

/// `/home/user/x` becomes `~/x`, even in the middle of a text.
fn mask_home(text: &str) -> String {
    let mut parts = text.split("/home/");
    let mut result = parts.next().unwrap_or("").to_owned();
    for part in parts {
        let ends = |c: char| "/:;,'\"()[]<>".contains(c) || c.is_whitespace();
        result.push('~');
        result.push_str(&part[part.find(ends).unwrap_or(part.len())..]);
    }
    result
}

fn mask_word(word: &str) -> String {
    let masked = mask_email(word);
    if masked == word {
        mask_values(word)
    } else {
        masked
    }
}

fn mask_email(word: &str) -> String {
    let is_email = word.split_once('@').is_some_and(|(start, domain)| {
        let domain = domain.trim_end_matches(|c: char| !c.is_alphanumeric());
        !start.is_empty()
            && domain.contains('.')
            && !UNIT_KINDS.iter().any(|kind| domain.ends_with(kind))
    });
    if is_email {
        "<email>".to_owned()
    } else {
        word.to_owned()
    }
}

fn replace_word(text: &str, name: &[char], marker: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        let size = match_name(&chars[i..], name).filter(|size| {
            let next = chars.get(i + size);
            ends_word(&chars[..i]) && next.is_none_or(|c| !c.is_alphanumeric())
        });
        if let Some(size) = size {
            result.push_str(marker);
            i += size;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// How many characters of the text the name takes. File and unit names write a space in other ways,
/// and a text cleaned before has one `#` in place of all the digits in a row.
fn match_name(text: &[char], name: &[char]) -> Option<usize> {
    let mut size = 0;
    for wanted in name {
        size += match (wanted, &text[size..]) {
            (' ', ['\\', 'x', '2', '0', ..]) => 4,
            (' ', ['%', '2', '0', ..]) => 3,
            (' ', ['\\', 'x', '#', ..]) => 3,
            (' ', ['%', '#', ..]) => 2,
            (' ', [' ' | '-' | '_' | '.', ..]) => 1,
            (digit, _) if digit.is_numeric() && size > 0 && text[size - 1] == '#' => 0,
            (digit, ['#', ..]) if digit.is_numeric() => 1,
            (wanted, [c, ..]) if c.to_lowercase().eq(wanted.to_lowercase()) => 1,
            _ => return None,
        };
    }
    Some(size)
}

/// Whether a new word may start after `before`. Escapes such as `%2F` and `\x2d` count as symbols,
/// also after their digits became `#`.
fn ends_word(before: &[char]) -> bool {
    let escape = |c: &char| c.is_ascii_hexdigit() || *c == '#';
    match before {
        [.., '%', a, b] | [.., '\\', 'x', a, b] if escape(a) && escape(b) => true,
        [.., last] => !last.is_alphanumeric(),
        [] => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redactor() -> Redactor {
        Redactor::new(&["ana7".to_owned(), "Ana Souza".to_owned()], "ship9")
    }

    fn message(text: &str) -> String {
        redactor().message(text)
    }

    #[test]
    fn joins_messages_that_only_differ_in_values() {
        for (a, b) in [
            ("failure in PID 123", "failure in PID 98765"),
            (
                "segfault at 7f3a ip 00007f12ab34cd56",
                "segfault at 9 ip 0000561deadbeef0",
            ),
            ("lease 192.0.2.1 lost", "lease 198.51.100.77 lost"),
            (
                "route 2001:db8::1 down",
                "route fe80::1ff:fe23:4567:890a down",
            ),
            ("usb aa:bb:cc:dd:ee:ff left", "usb 11:22:33:44:55:66 left"),
            (
                "id 3f2b8c1e-aaaa-4bbb-8ccc-1234567890ab.",
                "id 9e8d7c6b-1111-4222-8333-abcdefabcdef.",
            ),
        ] {
            assert_eq!(message(a), message(b));
        }
        assert_ne!(message("disk full"), message("disk slow"));
        assert_eq!(
            message("add: feed the cafe facade"),
            "add: feed the cafe facade"
        );
    }

    #[test]
    fn removes_what_identifies_the_person() {
        assert_eq!(
            message("ANA7 at ship9: /home/user/a b"),
            "<user> at <host>: ~/a b"
        );
        assert_eq!(message("hello ana souza!"), "hello <user>!");
        assert_eq!(message("open '/home/user.name/x'"), "open '~/x'");
        assert_eq!(message("from ana7@example.com to"), "from <email> to");
        assert_eq!(message("(someone@mail.services.example.com)"), "<email>");
        assert_eq!(
            message("failed app@tty.service."),
            "failed app@tty.service."
        );
        assert_eq!(message("file:%2Fhome%2Fana7%2Fx").matches("ana").count(), 0);
        // Cleaned before the person had this name.
        let old =
            Redactor::new(&["bia".to_owned()], "").message("file:%2Fsrv%2Fana7%2Fx \\x2dana7");
        assert!(old.contains("ana#"));
        assert_eq!(message(&old).matches("ana").count(), 0, "{old}");
        let long = Redactor::new(&["bia2024".to_owned()], "");
        assert_eq!(long.message("by bia#: x"), "by <user>: x");
        for space in ["\\x20", "%20"] {
            let old = Redactor::new(&["bia".to_owned()], "");
            let old = old.message(&format!("mnt-Ana{space}Souza"));
            assert_eq!(message(&old), "mnt-<user>", "{old}");
        }
        assert_eq!(message("banana7 stays banana#"), "banana# stays banana#");
    }

    #[test]
    fn neutralizes_the_terminal_and_limits_the_size() {
        // What is copied must be what the person saw.
        for hidden in ['\u{e0041}', '\u{ad}', '\u{3164}', '\u{fe0f}'] {
            assert_eq!(
                message(&format!("disk{hidden} failed")),
                message("disk failed")
            );
        }
        let text = message("a\u{1b}[31mb\u{202e}c\rd");
        assert!(text.chars().all(|c| !c.is_control() && c != '\u{202e}'));
        assert_eq!(message("\n\nfirst\nsecond"), "first");
        assert_eq!(message(&"é ".repeat(5000)).chars().count(), MAX_CHARS);
    }

    #[test]
    fn names_keep_the_numbers_that_matter() {
        for (raw, clean) in [
            ("dbus-org.bluez2.service", "dbus-org.bluez2.service"),
            ("user@1000.service", "user@#.service"),
            (
                "app-Vesktop@autostart.service",
                "app-Vesktop@autostart.service",
            ),
            ("app-firefox-4242.scope", "app-firefox-#.scope"),
            ("backup-ana7.service", "backup-<user>.service"),
            ("python3.14", "python3.14"),
            ("run-u101.service", "run-#.service"),
            ("run-r4f3ab2.scope", "run-#.scope"),
            (
                "mbsync@someone@example.com.service",
                "mbsync@<email>.service",
            ),
            ("mnt-192.0.2.1.mount", "mnt-#.mount"),
            ("tunnel-2001:db8::1.service", "tunnel-#.service"),
            ("sync[fe80::1]", "sync[#]"),
            ("std::fmt", "std::fmt"),
            ("mnt-Ana\\x20Souza.mount", "mnt-<user>.mount"),
            ("Ana-Souza_x", "<user>_x"),
            ("mnt-x\\x2dana7.mount", "mnt-x\\x2d<user>.mount"),
            ("sshd            (sshd.service)", "sshd (sshd.service)"),
        ] {
            assert_eq!(redactor().name(raw), clean);
        }
    }

    #[test]
    fn a_path_can_be_long_and_the_names_come_back() {
        let path = format!("/usr/lib/{}/ana7-ship9", "a".repeat(200));
        let clean = redactor().path(&path);
        assert!(clean.ends_with("/<user>-<host>"));
        assert_eq!(redactor().restore(&clean), path);
        assert_eq!(redactor().path("/opt/2001:db8::1/a"), "/opt/#/a");
    }

    #[test]
    fn common_names_stay() {
        let redactor = Redactor::new(&["root".to_owned(), String::new()], "localhost");
        assert_eq!(redactor.message("root at localhost"), "root at localhost");
    }

    #[test]
    fn punctuation_is_not_an_address() {
        assert_eq!(
            message("code 5: port :8080 std::fmt"),
            "code #: port :# std::fmt"
        );
    }

    #[test]
    fn crafted_text_stays_cheap_and_leaks_nothing_at_the_cut() {
        let start = std::time::Instant::now();
        for _ in 0..200 {
            message(&(":".repeat(60_000) + "1"));
        }
        assert!(start.elapsed().as_secs() < 5);
        let text = "1".repeat(MAX_INPUT - 3) + " ana7";
        assert!(!message(&text).contains("an"));
    }
}
