//! The time limit of the history.

use rusqlite::Connection;
use verify_core::errors::RETENTION;

use crate::Result;
use crate::store::{get, set};

/// When something dated after now was first noticed, and the last time it was looked for.
const AHEAD_SINCE: &str = "ahead_since";
const AHEAD_SEEN: &str = "ahead_seen";

/// Deletes what is past the time limit.
pub fn forget(connection: &Connection, now: i64) -> Result<()> {
    let limit = now - RETENTION;
    connection.execute("DELETE FROM errors WHERE last_seen < ?1", [limit])?;
    connection.execute("DELETE FROM boots WHERE start < ?1", [limit])?;

    // Kept while the clock was ahead, it would last too long. It may also be the clock of now that is
    // wrong, so the time counts from when it was noticed. A jump over the whole limit says more about
    // the clock than about the time that passed, and the count starts again.
    let sql = "SELECT EXISTS (SELECT 1 FROM errors WHERE last_seen > ?1)
        OR EXISTS (SELECT 1 FROM boots WHERE start > ?1)";
    let ahead: bool = connection.query_row(sql, [now], |row| row.get(0))?;
    let time = |key| -> Result<Option<i64>> {
        Ok(get(connection, key)?.and_then(|value| value.parse().ok()))
    };
    let continues = time(AHEAD_SEEN)?.is_some_and(|seen| (limit..=now).contains(&seen));
    let noticed = time(AHEAD_SINCE)?.filter(|_| continues).unwrap_or(now);
    if ahead && noticed >= limit {
        set(connection, AHEAD_SINCE, &noticed.to_string())?;
        return set(connection, AHEAD_SEEN, &now.to_string());
    }
    connection.execute("DELETE FROM errors WHERE last_seen > ?1", [now])?;
    connection.execute("DELETE FROM boots WHERE start > ?1", [now])?;
    let sql = "DELETE FROM meta WHERE key IN (?1, ?2)";
    connection.execute(sql, [AHEAD_SINCE, AHEAD_SEEN])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use verify_core::errors::{ErrorKey, Origin, Source};
    use verify_core::timeline::Boot;

    #[test]
    fn what_came_from_the_future_also_has_a_time_limit() {
        let folder = std::env::temp_dir().join(format!("verify-future-{}", std::process::id()));
        let path = folder.join("verify.sqlite");
        let future = 50 * RETENTION;
        let kept = |now| {
            let summary = Store::open(&path, now).unwrap().summary().unwrap();
            (summary.groups, summary.boots)
        };
        let mut store = Store::open(&path, future).unwrap();
        let mut writer = store.begin().unwrap();
        let key = ErrorKey {
            source: Source::Message,
            program: String::new(),
            unit: String::new(),
            text: String::new(),
        };
        writer
            .add(&key, &Origin::default(), future, future)
            .unwrap();
        let boot = Boot {
            start: future,
            kernel: String::new(),
            cut: false,
        };
        writer.add_boot("a", &boot).unwrap();
        writer.finish(future).unwrap();

        // A clock that is far behind for a while deletes nothing.
        assert_eq!(kept(0), (1, 1));
        assert_eq!(kept(3 * RETENTION), (1, 1));
        assert_eq!(kept(future), (1, 1));
        let noticed = 10 * RETENTION;
        assert_eq!(kept(noticed), (1, 1));
        assert_eq!(kept(noticed + RETENTION), (1, 1));
        assert_eq!(kept(noticed + RETENTION + 1), (0, 0));
        assert!(Store::delete(&path).unwrap());
    }
}
