//! Reads the `pacman.log` format and groups the changes by transaction.

/// What happened to a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Installed { version: String },
    Reinstalled { version: String },
    Removed { version: String },
    Upgraded { from: String, to: String },
    Downgraded { from: String, to: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub package: String,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    /// Date and time of the first line of the transaction, as written in the log.
    pub started_at: String,
    /// False if it failed, was interrupted or the log does not show its end.
    pub completed: bool,
    pub changes: Vec<Change>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct History {
    /// In log order, oldest first.
    pub transactions: Vec<Transaction>,
    /// Lines Verify could not understand.
    pub unknown_lines: usize,
}

enum Event {
    Started,
    Completed,
    Failed,
    Changed(Change),
    /// A known line that does not change the history, such as hooks and warnings.
    Irrelevant,
}

impl History {
    /// The last transaction that touched packages. An interrupted one counts: it is the most
    /// likely to break something.
    pub fn last_change(&self) -> Option<&Transaction> {
        self.transactions
            .iter()
            .rev()
            .find(|item| !item.changes.is_empty())
    }
}

/// Builds the history line by line, without the whole log in memory.
/// Unknown lines are counted and do not stop the reading.
#[derive(Default)]
pub struct HistoryBuilder {
    history: History,
    open: Option<Transaction>,
}

impl HistoryBuilder {
    pub fn push_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let Some((time, event)) = parse_line(line) else {
            return self.push_unknown();
        };
        match event {
            Event::Started => {
                // If the previous one is still open, the log did not record its end.
                let previous = self.open.replace(begin(time));
                self.history.transactions.extend(previous);
            }
            Event::Changed(change) => {
                // Without a recorded start (a cut log), the change must not vanish.
                let transaction = self.open.get_or_insert_with(|| begin(time));
                transaction.changes.push(change);
            }
            Event::Completed | Event::Failed => match self.open.take() {
                Some(mut transaction) => {
                    transaction.completed = matches!(event, Event::Completed);
                    self.history.transactions.push(transaction);
                }
                None => self.push_unknown(),
            },
            Event::Irrelevant => {}
        }
    }

    /// Counts a line that was not even read, for being too long.
    pub fn push_unknown(&mut self) {
        self.history.unknown_lines += 1;
    }

    pub fn finish(mut self) -> History {
        self.history.transactions.extend(self.open);
        self.history
    }
}

fn begin(time: &str) -> Transaction {
    Transaction {
        started_at: time.to_owned(),
        completed: false,
        changes: Vec::new(),
    }
}

fn parse_line(line: &str) -> Option<(&str, Event)> {
    let (time, rest) = line.strip_prefix('[')?.split_once("] [")?;
    if !is_time(time) {
        return None;
    }
    let (source, message) = rest.split_once(']')?;
    let event = match source {
        "ALPM" => parse_message(message.trim_start())?,
        "PACMAN" | "ALPM-SCRIPTLET" => Event::Irrelevant,
        _ => return None,
    };
    Some((time, event))
}

// These texts go to the terminal. A tampered log could carry control sequences or invisible
// characters, so only what pacman really writes gets through.
fn is_time(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || "-+:T ".contains(c))
}

fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_graphic())
}

fn parse_message(message: &str) -> Option<Event> {
    match message {
        "transaction started" => return Some(Event::Started),
        "transaction completed" => return Some(Event::Completed),
        "transaction failed" | "transaction interrupted" => return Some(Event::Failed),
        _ => {}
    }

    let (verb, rest) = message.split_once(' ')?;
    if matches!(verb, "running" | "warning:" | "error:") {
        return Some(Event::Irrelevant);
    }

    let (package, detail) = rest.split_once(" (")?;
    let detail = detail.strip_suffix(')')?;
    if !is_plain(package) {
        return None;
    }
    let version = || is_plain(detail).then(|| detail.to_owned());
    let versions = || {
        let (from, to) = detail.split_once(" -> ")?;
        (is_plain(from) && is_plain(to)).then(|| (from.to_owned(), to.to_owned()))
    };
    let action = match verb {
        "installed" => Action::Installed {
            version: version()?,
        },
        "reinstalled" => Action::Reinstalled {
            version: version()?,
        },
        "removed" => Action::Removed {
            version: version()?,
        },
        "upgraded" => versions().map(|(from, to)| Action::Upgraded { from, to })?,
        "downgraded" => versions().map(|(from, to)| Action::Downgraded { from, to })?,
        _ => return None,
    };
    Some(Event::Changed(Change {
        package: package.to_owned(),
        action,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_log(log: &str) -> History {
        let mut builder = HistoryBuilder::default();
        log.lines().for_each(|line| builder.push_line(line));
        builder.finish()
    }

    /// Builds a log from ALPM messages.
    fn alpm(messages: &[&str]) -> String {
        messages
            .iter()
            .map(|m| format!("[2026-12-27T17:30:45-0300] [ALPM] {m}\n"))
            .collect()
    }

    #[test]
    fn reads_every_kind_of_change() {
        let history = parse_log(&alpm(&[
            "transaction started",
            "installed a (1.0-1)",
            "reinstalled b (2.0-1)",
            "removed c (1:3.0-1)",
            "upgraded d (4.0-1 -> 4.1-1)",
            "downgraded e (5.1-1 -> 5.0-1)",
            "transaction completed",
        ]));

        let actions: Vec<_> = history.transactions[0]
            .changes
            .iter()
            .map(|c| (c.package.as_str(), c.action.clone()))
            .collect();
        let s = String::from;
        assert_eq!(
            actions,
            [
                (
                    "a",
                    Action::Installed {
                        version: s("1.0-1")
                    }
                ),
                (
                    "b",
                    Action::Reinstalled {
                        version: s("2.0-1")
                    }
                ),
                (
                    "c",
                    Action::Removed {
                        version: s("1:3.0-1")
                    }
                ),
                (
                    "d",
                    Action::Upgraded {
                        from: s("4.0-1"),
                        to: s("4.1-1")
                    }
                ),
                (
                    "e",
                    Action::Downgraded {
                        from: s("5.1-1"),
                        to: s("5.0-1")
                    }
                ),
            ]
        );
        assert!(history.transactions[0].completed);
        assert_eq!(history.unknown_lines, 0);
    }

    #[test]
    fn failure_interruption_and_missing_end_are_incomplete() {
        let history = parse_log(&alpm(&[
            "transaction started",
            "transaction failed",
            "transaction started",
            "transaction interrupted",
            "transaction started",
            "installed a (1-1)",
            "transaction started",
            "transaction completed",
            "transaction started",
        ]));

        let completed: Vec<_> = history.transactions.iter().map(|t| t.completed).collect();
        assert_eq!(completed, [false, false, false, true, false]);
        assert_eq!(history.transactions[2].changes.len(), 1);
    }

    #[test]
    fn an_interrupted_transaction_is_the_last_change() {
        let history = parse_log(&alpm(&[
            "transaction started",
            "installed a (1-1)",
            "transaction completed",
            "transaction started",
            "upgraded b (1-1 -> 2-1)",
            "transaction interrupted",
            "transaction started",
            "transaction completed",
        ]));
        assert_eq!(history.last_change().unwrap().changes[0].package, "b");
        assert_eq!(History::default().last_change(), None);
    }

    #[test]
    fn a_change_without_a_start_is_not_lost() {
        let history = parse_log(&alpm(&["installed a (1-1)", "transaction completed"]));
        assert_eq!(history.transactions.len(), 1);
        assert_eq!(history.transactions[0].changes.len(), 1);
    }

    #[test]
    fn an_unknown_line_is_counted_and_reading_goes_on() {
        let log = format!(
            "loose text\n[\n[x] [ALPM] installed a (1-1)\n{}",
            alpm(&[
                "transaction completed",
                "transaction started",
                "teleported a (1-1)",
                "upgraded b (no arrow)",
                "installed c (1-1)",
                "transaction completed",
            ])
        );
        let history = parse_log(&log);
        assert_eq!(history.unknown_lines, 6);
        assert_eq!(history.transactions.len(), 1);
        assert_eq!(history.transactions[0].changes[0].package, "c");
    }

    #[test]
    fn hooks_warnings_and_scriptlets_are_known() {
        let log = "[2026-12-27T17:30:45-0300] [PACMAN] Running 'pacman -Syu'\n\
                   [2026-12-27T17:30:45-0300] [ALPM] running 'x.hook'...\n\
                   [2026-12-27T17:30:45-0300] [ALPM] warning: something (x)\n\
                   [2026-12-27T17:30:45-0300] [ALPM-SCRIPTLET] ==> root: 296\n\
                   [2026-12-27T17:30:45-0300] [ALPM-SCRIPTLET] \n";
        assert_eq!(parse_log(log), History::default());
    }

    #[test]
    fn accepts_the_date_of_old_logs() {
        let history = parse_log("[2018-03-01 09:15] [ALPM] installed a (1-1)\n");
        assert_eq!(history.transactions[0].started_at, "2018-03-01 09:15");
    }

    #[test]
    fn refuses_characters_that_fool_the_terminal() {
        for bad in ["a\u{1b}[31m", "a\rb", "a\u{7}", "a\u{202e}b", "a b"] {
            for message in [
                format!("installed {bad} (1-1)"),
                format!("removed a ({bad})"),
                format!("upgraded a (1-1 -> {bad})"),
            ] {
                let history = parse_log(&alpm(&[&message]));
                assert!(history.transactions.is_empty(), "{message:?}");
                assert_eq!(history.unknown_lines, 1, "{message:?}");
            }
        }
        let history = parse_log("[2026\u{1b}[2J] [ALPM] installed a (1-1)\n");
        assert_eq!((history.transactions.len(), history.unknown_lines), (0, 1));
    }
}
