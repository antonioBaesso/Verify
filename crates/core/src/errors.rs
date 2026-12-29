//! Grouped errors and the decision about what is new.

use std::collections::HashMap;

const DAY: i64 = 24 * 60 * 60;
/// How long data is kept. An error not seen for longer than this is forgotten.
pub const RETENTION: i64 = 90 * DAY;
/// With less history than this before the change, "new" may only mean "never seen".
const ENOUGH_HISTORY: i64 = 7 * DAY;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// An error message written by a program.
    Message,
    /// An error message the journal did not hand over, for being too long.
    Unreadable,
    /// A systemd unit that is in the failed state.
    FailedUnit,
    /// Of the person, with the same name as a special one of the system.
    FailedUserUnit,
}

/// What makes two errors equal. The texts already went through the `Redactor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorKey {
    pub source: Source,
    pub program: String,
    pub unit: String,
    /// Only for `Source::Message`.
    pub text: String,
}

/// What failed, to find the package behind it. It does not make two errors different.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    /// Path of the program. Empty if it is not known or could not come from a package.
    pub program: String,
    /// The unit the message is about, when another one wrote it. Empty if it is the same.
    pub unit: String,
}

/// Times are seconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorGroup {
    pub key: ErrorKey,
    pub origin: Origin,
    pub first_seen: i64,
    pub last_seen: i64,
    pub count: u64,
}

/// New errors in one comparison. Each one costs time to look for suspects.
const MAX_NEW: usize = 1_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Comparison {
    /// Newest first.
    pub new: Vec<ErrorGroup>,
    /// New errors left out, for being over the limit.
    pub omitted: u64,
    pub known: Vec<ErrorGroup>,
    /// How many days of history exist before the change, if they are few.
    pub short_history_days: Option<i64>,
}

/// Splits what appeared from `change` on from what already existed.
/// `history_start` is since when there is data.
pub fn compare(mut groups: Vec<ErrorGroup>, change: i64, history_start: i64) -> Comparison {
    groups.sort_by_key(|g| std::cmp::Reverse(g.last_seen));
    let (new, known) = groups.into_iter().partition(|g| g.first_seen >= change);
    let (new, omitted) = limit(new);
    let before = (change - history_start).max(0);
    Comparison {
        new,
        omitted,
        known,
        short_history_days: (before < ENOUGH_HISTORY).then_some(before / DAY),
    }
}

/// Any program can write thousands of different errors. The newest of each unit stay, so a noisy
/// one does not hide the others.
fn limit(new: Vec<ErrorGroup>) -> (Vec<ErrorGroup>, u64) {
    let omitted = new.len().saturating_sub(MAX_NEW);
    if omitted == 0 {
        return (new, 0);
    }
    let mut units: HashMap<String, usize> = HashMap::new();
    let mut ranked: Vec<_> = new
        .into_iter()
        .map(|group| {
            let position = units.entry(group.key.unit.clone()).or_default();
            *position += 1;
            (*position, group)
        })
        .collect();
    ranked.sort_by_key(|(position, _)| *position);
    ranked.truncate(MAX_NEW);
    let mut kept: Vec<_> = ranked.into_iter().map(|(_, group)| group).collect();
    kept.sort_by_key(|group| std::cmp::Reverse(group.last_seen));
    (kept, omitted as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(text: &str, first_seen: i64, last_seen: i64) -> ErrorGroup {
        let key = ErrorKey {
            source: Source::Message,
            program: String::new(),
            unit: String::new(),
            text: text.to_owned(),
        };
        ErrorGroup {
            key,
            origin: Origin::default(),
            first_seen,
            last_seen,
            count: 1,
        }
    }

    #[test]
    fn only_what_did_not_exist_before_the_change_is_new() {
        let groups = vec![
            group("old and back", 50 * DAY, 101 * DAY),
            group("at the same time", 100 * DAY, 100 * DAY),
            group("after", 101 * DAY, 102 * DAY),
        ];
        let result = compare(groups, 100 * DAY, 0);
        let texts: Vec<_> = result.new.iter().map(|g| g.key.text.as_str()).collect();
        assert_eq!(texts, ["after", "at the same time"]);
        assert_eq!(result.known.len(), 1);
        assert_eq!(result.short_history_days, None);
    }

    #[test]
    fn a_noisy_unit_does_not_hide_the_others() {
        let mut quiet = group("quiet", 1, 1);
        quiet.key.unit = "quiet.service".to_owned();
        let noisy = (0..5_000).map(|i| group(&i.to_string(), 2, 2 + i));
        let result = compare(noisy.chain([quiet]).collect(), 0, 0);
        assert_eq!((result.new.len(), result.omitted), (MAX_NEW, 4_001));
        assert_eq!(result.new.first().unwrap().key.text, "4999");
        assert_eq!(result.new.last().unwrap().key.text, "quiet");
    }

    #[test]
    fn warns_when_there_is_little_history() {
        let days = |change, start| compare(vec![], change, start).short_history_days;
        assert_eq!(days(10 * DAY, 8 * DAY), Some(2));
        assert_eq!(days(10 * DAY, 3 * DAY), None);
        assert_eq!(days(10 * DAY, 12 * DAY), Some(0));
    }
}
