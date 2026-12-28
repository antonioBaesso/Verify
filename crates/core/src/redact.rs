//! Removes personal data and changing values from texts that come from the system.
//!
//! One step serves two goals: equal messages become one, and what is kept does not identify the
//! person or the machine. It only recognizes known formats.

const MAX_CHARS: usize = 300;
const MAX_NAME: usize = 100;
/// Longer input is cut before any work, so a crafted text cannot make it slow.
const MAX_INPUT: usize = 2000;
const UNIT_KINDS: [&str; 7] = [
    ".service", ".scope", ".socket", ".timer", ".mount", ".slice", ".target",
];

pub struct Redactor {
    names: Vec<(Vec<char>, &'static str)>,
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
        // Longest first: replacing "ana" in "ana souza" would leave the surname behind.
        names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        Self { names }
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

    /// Cleans the name of a program or unit, keeping the numbers that tell it apart.
    pub fn name(&self, text: &str) -> String {
        let visible = visible(&shorten(text));
        // Many spaces could push the rest of the line out of sight.
        let one_line = visible.split_whitespace().collect::<Vec<_>>().join(" ");
        let clean = mask_ipv4(&self.replace_names(&mask_home(&one_line)));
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

    fn replace_names(&self, text: &str) -> String {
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
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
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

/// Four short numbers joined by dots. A version such as `3.14.1` stays.
fn mask_ipv4(text: &str) -> String {
    let is_part = |c: char| c.is_ascii_digit() || c == '.';
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(is_part) {
        let end = rest[start..]
            .find(|c| !is_part(c))
            .map_or(rest.len(), |size| start + size);
        let run = &rest[start..end];
        let numbers: Vec<_> = run.trim_matches('.').split('.').collect();
        result.push_str(&rest[..start]);
        if numbers.len() == 4 && numbers.iter().all(|n| (1..=3).contains(&n.len())) {
            result.push_str(&run.replace(run.trim_matches('.'), "#"));
        } else {
            result.push_str(run);
        }
        rest = &rest[end..];
    }
    result + rest
}

/// Numbers, addresses and hexadecimal identifiers become `#`.
fn mask_values(text: &str) -> String {
    let text = mask_uuids(text);
    // `aa:bb:cc` is an address, while the `add` in `add: failed` is a word.
    let has_address = text.matches(':').count() >= 2;
    let mut result = String::new();
    let mut token = String::new();
    for c in text.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(|c| c.is_alphanumeric()) {
            token.push(c);
            continue;
        }
        if is_hex_value(&token, has_address) {
            push_mark(&mut result);
        } else {
            for c in token.chars() {
                if c.is_numeric() {
                    push_mark(&mut result)
                } else {
                    result.push(c)
                }
            }
        }
        token.clear();
        result.extend(c);
    }
    join_addresses(&result)
}

/// Addresses of the same kind vary in length: `#:#::#` and `#:#` both become `#`.
fn join_addresses(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(['#', ':']) {
        let end = rest[start..]
            .find(|c| c != '#' && c != ':')
            .map_or(rest.len(), |size| start + size);
        let run = &rest[start..end];
        result.push_str(&rest[..start]);
        if run.contains('#') {
            // A single colon at the edge is punctuation, as in `code 5:` or `:8080`.
            let edge = |inner: &str| {
                if run.len() - inner.len() == 1 {
                    ":"
                } else {
                    ""
                }
            };
            result.push_str(edge(run.trim_start_matches(':')));
            result.push('#');
            result.push_str(edge(run.trim_end_matches(':')));
        } else {
            result.push_str(run);
        }
        rest = &rest[end..];
    }
    result + rest
}

fn is_hex_value(token: &str, has_address: bool) -> bool {
    let digits = token.strip_prefix("0x").unwrap_or(token);
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_hexdigit())
        && (digits.contains(|c: char| c.is_ascii_digit())
            || digits.len() >= 8
            || (has_address && digits.len() <= 4))
}

fn mask_uuids(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let is_uuid = |part: &[char]| {
        part.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == '-',
            _ => c.is_ascii_hexdigit(),
        })
    };
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars.get(i..i + 36).is_some_and(is_uuid) {
            result.push('#');
            i += 36;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

fn push_mark(text: &mut String) {
    if !text.ends_with('#') {
        text.push('#');
    }
}

fn replace_word(text: &str, name: &[char], marker: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let same = |(a, b): (&char, &char)| a.to_lowercase().eq(b.to_lowercase());
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        let end = i + name.len();
        let found = chars
            .get(i..end)
            .is_some_and(|part| part.iter().zip(name).all(same))
            && ends_word(&chars[..i])
            && chars.get(end).is_none_or(|c| !c.is_alphanumeric());
        if found {
            result.push_str(marker);
            i = end;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Whether a new word may start after `before`. Escapes such as `%2F` and `\x2d` count as symbols.
fn ends_word(before: &[char]) -> bool {
    let escape = |c: &char| c.is_ascii_hexdigit();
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
        assert_eq!(message("banana7 stays banana#"), "banana# stays banana#");
    }

    #[test]
    fn neutralizes_the_terminal_and_limits_the_size() {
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
            ("mnt-x\\x2dana7.mount", "mnt-x\\x2d<user>.mount"),
            ("sshd            (sshd.service)", "sshd (sshd.service)"),
        ] {
            assert_eq!(redactor().name(raw), clean);
        }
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
