//! What happened to the computer, in order: package changes, boots, kernel changes and new errors.

use crate::errors::ErrorGroup;
use crate::pacman::Transaction;
use crate::suspects::Suspects;

/// Times are seconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boot {
    pub start: i64,
    /// Version of the kernel. Empty if it is not known.
    pub kernel: String,
    /// The journal erased the beginning: it started before this time, and it is not known when.
    pub cut: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event<'a> {
    Transaction(&'a Transaction),
    Boot {
        kernel: &'a str,
        /// The kernel of the boot before, if this one is different.
        previous: Option<&'a str>,
    },
    /// The first time an error appeared. The suspects are missing if they could not be looked for.
    Error(&'a ErrorGroup, Option<&'a Suspects>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Item<'a> {
    pub time: i64,
    pub event: Event<'a>,
}

/// Both ends of the period are part of it.
pub struct Filter<'a> {
    pub since: i64,
    pub until: i64,
    /// Only transactions that changed this package and errors that suspect it.
    pub package: Option<&'a str>,
}

/// Oldest first. `errors` pairs each new error with its suspects.
pub fn timeline<'a>(
    transactions: &'a [(i64, Transaction)],
    boots: &'a [Boot],
    errors: impl Iterator<Item = (&'a ErrorGroup, Option<&'a Suspects>)>,
    filter: &Filter,
) -> Vec<Item<'a>> {
    let mut items: Vec<_> = transactions
        .iter()
        .map(|(time, transaction)| Item {
            time: *time,
            event: Event::Transaction(transaction),
        })
        .collect();
    items.extend(boot_items(boots));
    items.extend(errors.map(|(group, suspects)| Item {
        time: group.first_seen,
        event: Event::Error(group, suspects),
    }));
    items.retain(|item| {
        let inside = (filter.since..=filter.until).contains(&item.time);
        inside && filter.package.is_none_or(|name| involves(item, name))
    });
    items.sort_by_key(|item| item.time);
    items
}

fn boot_items(boots: &[Boot]) -> Vec<Item<'_>> {
    let mut sorted: Vec<_> = boots.iter().collect();
    sorted.sort_by_key(|boot| boot.start);
    let mut items = Vec::new();
    let mut last_kernel = None;
    for boot in sorted.into_iter().filter(|boot| !boot.cut) {
        let kernel = Some(boot.kernel.as_str()).filter(|kernel| !kernel.is_empty());
        items.push(Item {
            time: boot.start,
            event: Event::Boot {
                kernel: &boot.kernel,
                previous: last_kernel.filter(|_| kernel.is_some() && kernel != last_kernel),
            },
        });
        last_kernel = kernel.or(last_kernel);
    }
    items
}

fn involves(item: &Item, package: &str) -> bool {
    match item.event {
        Event::Transaction(transaction) => {
            let mut changes = transaction.changes.iter();
            changes.any(|change| change.package == package)
        }
        Event::Boot { .. } => false,
        Event::Error(_, suspects) => {
            let mut all = suspects.into_iter().flat_map(|suspects| &suspects.list);
            all.any(|suspect| suspect.change.package == package)
                || suspects.is_some_and(|found| found.others.iter().any(|name| name == package))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::{ErrorKey, Origin, Source};
    use crate::pacman::{Action, Change};
    use crate::suspects::{Confidence, Suspect};

    fn change(package: &str) -> Change {
        Change {
            package: package.to_owned(),
            action: Action::Installed {
                version: "1-1".to_owned(),
            },
        }
    }

    fn transaction(package: &str) -> Transaction {
        Transaction {
            started_at: String::new(),
            completed: true,
            changes: vec![change(package)],
        }
    }

    fn boot(start: i64, kernel: &str) -> Boot {
        Boot {
            start,
            kernel: kernel.to_owned(),
            cut: false,
        }
    }

    fn error(first_seen: i64) -> ErrorGroup {
        ErrorGroup {
            key: ErrorKey {
                source: Source::Message,
                program: String::new(),
                unit: String::new(),
                text: String::new(),
            },
            origin: Origin::default(),
            first_seen,
            last_seen: first_seen,
            count: 1,
        }
    }

    fn times(items: &[Item]) -> Vec<i64> {
        items.iter().map(|item| item.time).collect()
    }

    #[test]
    fn puts_everything_in_order_and_filters_by_period_and_package() {
        let transactions = [(10, transaction("a")), (30, transaction("b"))];
        let boots = [boot(20, "1"), boot(40, "2")];
        let errors = [error(25), error(45)];
        let suspects = Suspects {
            list: vec![Suspect {
                change: change("a"),
                confidence: Confidence::Low,
                reasons: vec![],
            }],
            others: vec!["d".to_owned()],
        };
        let find = |since, until, package| {
            let both = errors.iter().zip([Some(&suspects), None]);
            let filter = Filter {
                since,
                until,
                package,
            };
            times(&timeline(&transactions, &boots, both, &filter))
        };
        assert_eq!(find(0, 100, None), [10, 20, 25, 30, 40, 45]);
        assert_eq!(find(20, 30, None), [20, 25, 30]);
        assert_eq!(find(0, 100, Some("a")), [10, 25]);
        assert_eq!(find(0, 100, Some("d")), [25]);
        assert!(find(0, 100, Some("c")).is_empty());
        assert!(find(50, 0, None).is_empty());
    }

    #[test]
    fn tells_when_the_kernel_changed() {
        let previous = |boots: &[Boot]| -> Vec<Option<String>> {
            let items = boot_items(boots);
            let kernels = items.iter().map(|item| match item.event {
                Event::Boot { previous, .. } => previous.map(str::to_owned),
                _ => unreachable!(),
            });
            kernels.collect()
        };
        let one = Some("1".to_owned());
        assert_eq!(
            previous(&[boot(4, "2"), boot(1, "1"), boot(2, "1"), boot(3, "")]),
            [None, None, None, one.clone()]
        );
        // It is not known when this one started.
        let cut = Boot {
            cut: true,
            ..boot(2, "")
        };
        assert_eq!(previous(&[boot(1, "1"), cut, boot(3, "2")]), [None, one]);
    }
}
