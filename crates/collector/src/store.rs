//! Local history in SQLite. Keeps errors already grouped and without known personal data.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use verify_core::errors::{ErrorGroup, ErrorKey, Origin, Source};
use verify_core::timeline::Boot;

use crate::retention::forget;
use crate::{Result, schema, theme};

/// Limits of groups, so a program that makes up messages can neither fill the disk nor push out
/// the errors of others.
const MAX_GROUPS: i64 = 20_000;
const MAX_GROUPS_PER_UNIT: i64 = 500;

const MESSAGE: i64 = 0;
const FAILED_UNIT: i64 = 1;
const UNREADABLE: i64 = 2;
const FAILED_USER_UNIT: i64 = 3;

pub struct Store {
    connection: Connection,
}

pub struct Summary {
    pub groups: u64,
    /// Starts of the computer.
    pub boots: u64,
    /// Since when there is data. `None` if nothing was collected.
    pub history_start: Option<i64>,
    pub last_collection: Option<i64>,
    /// The last collection only saw the person's own messages.
    pub limited: bool,
    /// Errors not kept so far, for being over the limits.
    pub dropped: u64,
}

/// `$XDG_STATE_HOME/verify/verify.sqlite`, or the default in `~/.local/state`.
pub fn default_path() -> Option<PathBuf> {
    // The specification says to ignore relative paths.
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let state =
        absolute("XDG_STATE_HOME").or_else(|| Some(absolute("HOME")?.join(".local/state")))?;
    Some(state.join("verify/verify.sqlite"))
}

/// The folder of this file, for the person only.
pub fn private_folder(path: &Path) -> io::Result<()> {
    let Some(folder) = path.parent() else {
        return Ok(());
    };
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    fs::set_permissions(folder, Permissions::from_mode(0o700))
}

impl Store {
    /// Opens the database, creating the folder and the file for the person only. What is past the
    /// time limit goes away here, so it does not depend on a new collection.
    pub fn open(path: &Path, now: i64) -> Result<Self> {
        private_folder(path)?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(path)?;
        file.set_permissions(Permissions::from_mode(0o600))?;
        drop(file);

        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(10))?;
        // What is deleted really leaves the file.
        connection.pragma_update(None, "secure_delete", "ON")?;
        // The version is read inside the transaction: the timer may be updating the file too.
        let update = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        schema::update(&update)?;
        forget(&update, now)?;
        update.commit()?;
        Ok(Self { connection })
    }

    /// Deletes everything Verify keeps. Returns false if there was nothing.
    pub fn delete(path: &Path) -> io::Result<bool> {
        let mut journal = path.as_os_str().to_owned();
        journal.push("-journal");
        let mut found = false;
        for file in [path, Path::new(&journal), &theme::place(path)] {
            match fs::remove_file(file) {
                Ok(()) => found = true,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        if let Some(folder) = path.parent() {
            // It only goes if it is empty: the person may have put something there.
            let _ = fs::remove_dir(folder);
        }
        Ok(found)
    }

    pub fn groups(&self) -> Result<Vec<ErrorGroup>> {
        let sql = "SELECT source, program, unit, text, first_seen, last_seen, count,
                 failed_program, failed_unit FROM errors";
        let mut query = self.connection.prepare(sql)?;
        let rows = query.query_map([], |row| {
            let source = match row.get(0)? {
                FAILED_UNIT => Source::FailedUnit,
                FAILED_USER_UNIT => Source::FailedUserUnit,
                UNREADABLE => Source::Unreadable,
                _ => Source::Message,
            };
            Ok(ErrorGroup {
                key: ErrorKey {
                    source,
                    program: row.get(1)?,
                    unit: row.get(2)?,
                    text: row.get(3)?,
                },
                origin: Origin {
                    program: row.get(7)?,
                    unit: row.get(8)?,
                },
                first_seen: row.get(4)?,
                last_seen: row.get(5)?,
                count: row.get::<_, i64>(6)?.unsigned_abs(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        get(&self.connection, key)
    }

    /// Each start of the computer, with its identifier.
    pub fn boots(&self) -> Result<Vec<(String, Boot)>> {
        boots(&self.connection)
    }

    pub fn summary(&self) -> Result<Summary> {
        let groups: i64 = self
            .connection
            .query_row("SELECT count(*) FROM errors", [], |r| r.get(0))?;
        let boots: i64 = self
            .connection
            .query_row("SELECT count(*) FROM boots", [], |r| r.get(0))?;
        let number = |key| -> Result<Option<i64>> {
            Ok(get(&self.connection, key)?.and_then(|value| value.parse().ok()))
        };
        Ok(Summary {
            groups: groups.unsigned_abs(),
            boots: boots.unsigned_abs(),
            history_start: number("history_start")?,
            last_collection: number("last_collection")?,
            limited: get(&self.connection, "limited")?.as_deref() == Some("1"),
            dropped: number("dropped")?.unwrap_or(0).unsigned_abs(),
        })
    }

    /// A whole collection goes in at once or not at all, and two never mix.
    pub fn begin(&mut self) -> Result<Writer<'_>> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let groups = transaction.query_row("SELECT count(*) FROM errors", [], |row| row.get(0))?;
        Ok(Writer {
            transaction,
            groups,
            dropped: 0,
        })
    }
}

pub struct Writer<'a> {
    transaction: Transaction<'a>,
    groups: i64,
    /// Errors that did not fit in the limit of groups.
    pub dropped: u64,
}

impl Writer<'_> {
    pub fn get(&self, key: &str) -> Result<Option<String>> {
        get(&self.transaction, key)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        set(&self.transaction, key, value)
    }

    pub fn boots(&self) -> Result<Vec<(String, Boot)>> {
        boots(&self.transaction)
    }

    pub fn add_boot(&self, id: &str, boot: &Boot) -> Result<()> {
        self.transaction
            .prepare_cached(
                "INSERT INTO boots VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE
                 SET start = min(start, excluded.start),
                     kernel = coalesce(nullif(excluded.kernel, ''), kernel)",
            )?
            .execute(params![id, boot.start, boot.kernel])?;
        Ok(())
    }

    /// One dated after now stays: it may be the clock of now that is wrong.
    pub fn remove_boot(&self, id: &str, now: i64) -> Result<()> {
        let sql = "DELETE FROM boots WHERE id = ?1 AND start <= ?2";
        self.transaction.execute(sql, params![id, now])?;
        Ok(())
    }

    /// Adds an error to its group. A unit that is still failed does not count again.
    pub fn add(&mut self, key: &ErrorKey, origin: &Origin, first: i64, last: i64) -> Result<()> {
        let source = match key.source {
            Source::Message => MESSAGE,
            Source::FailedUnit => FAILED_UNIT,
            Source::FailedUserUnit => FAILED_USER_UNIT,
            Source::Unreadable => UNREADABLE,
        };
        let updated = self.transaction.prepare_cached(
            "UPDATE errors SET first_seen = min(first_seen, ?5), last_seen = max(last_seen, ?6),
                 count = count + (source NOT IN (1, 3) OR ?5 > last_seen),
                 failed_program = coalesce(nullif(?7, ''), failed_program),
                 failed_unit = coalesce(nullif(?8, ''), failed_unit)
             WHERE source = ?1 AND program = ?2 AND unit = ?3 AND text = ?4",
        )?.execute(params![source, key.program, key.unit, key.text, first, last, origin.program, origin.unit])?;
        if updated > 0 {
            return Ok(());
        }
        // There are few failed units, and they are read last: they always fit.
        let failed = [FAILED_UNIT, FAILED_USER_UNIT].contains(&source);
        if !failed && (self.groups >= MAX_GROUPS || self.is_full(&key.unit)?) {
            self.dropped += 1;
            return Ok(());
        }
        self.transaction
            .prepare_cached("INSERT INTO errors VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)")?
            .execute(params![
                source,
                key.program,
                key.unit,
                key.text,
                first,
                last,
                origin.program,
                origin.unit
            ])?;
        self.groups += 1;
        Ok(())
    }

    fn is_full(&self, unit: &str) -> Result<bool> {
        let sql = "SELECT count(*) FROM errors WHERE unit = ?1";
        let count: i64 = self
            .transaction
            .prepare_cached(sql)?
            .query_row([unit], |row| row.get(0))?;
        Ok(count >= MAX_GROUPS_PER_UNIT)
    }

    /// Applies the time limit and saves everything.
    pub fn finish(self, now: i64) -> Result<()> {
        let before: u64 = self
            .get("dropped")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        self.set("dropped", &(before + self.dropped).to_string())?;
        forget(&self.transaction, now)?;
        self.transaction.commit()?;
        Ok(())
    }
}

fn boots(connection: &Connection) -> Result<Vec<(String, Boot)>> {
    let mut query = connection.prepare("SELECT id, start, kernel FROM boots")?;
    let rows = query.query_map([], |row| {
        let boot = Boot {
            start: row.get(1)?,
            kernel: row.get(2)?,
            cut: false,
        };
        Ok((row.get(0)?, boot))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(connection: &Connection, key: &str) -> Result<Option<String>> {
    let sql = "SELECT value FROM meta WHERE key = ?1";
    Ok(connection
        .query_row(sql, [key], |row| row.get(0))
        .optional()?)
}

pub fn set(connection: &Connection, key: &str, value: &str) -> Result<()> {
    let sql = "INSERT INTO meta VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = excluded.value";
    connection.execute(sql, params![key, value])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use verify_core::errors::RETENTION;

    #[test]
    fn one_noisy_program_does_not_push_out_the_others() {
        let folder = std::env::temp_dir().join(format!("verify-store-{}", std::process::id()));
        let path = folder.join("verify.sqlite");
        let key = |source, unit: &str, text: String| ErrorKey {
            source,
            program: String::new(),
            unit: unit.to_owned(),
            text,
        };
        let none = Origin::default();
        let mut store = Store::open(&path, 0).unwrap();
        let mut writer = store.begin().unwrap();
        for i in 0..MAX_GROUPS_PER_UNIT + 5 {
            writer
                .add(
                    &key(Source::Message, "noisy.service", i.to_string()),
                    &none,
                    1,
                    1,
                )
                .unwrap();
        }
        writer
            .add(
                &key(Source::Message, "quiet.service", "real".to_owned()),
                &none,
                1,
                1,
            )
            .unwrap();
        writer
            .add(
                &key(Source::FailedUnit, "noisy.service", String::new()),
                &none,
                1,
                1,
            )
            .unwrap();
        let boot = "INSERT INTO boots VALUES ('a', 1, '7.4.0')";
        writer.transaction.execute(boot, []).unwrap();
        writer.finish(1).unwrap();
        let summary = store.summary().unwrap();
        assert_eq!(
            (summary.groups, summary.boots, summary.dropped),
            (502, 1, 5)
        );

        // Opening is enough to forget what is past the time limit.
        let store = Store::open(&path, RETENTION + 2).unwrap();
        let summary = store.summary().unwrap();
        assert_eq!((summary.groups, summary.boots), (0, 0));
        assert!(Store::delete(&path).unwrap());
    }

    #[test]
    fn a_history_from_the_first_version_is_kept() {
        let folder = std::env::temp_dir().join(format!("verify-schema-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("verify.sqlite");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(schema::SCHEMA_1).unwrap();
        old.execute("INSERT INTO errors VALUES (0, 'p', 'u', 't', 5, 6, 7)", [])
            .unwrap();
        drop(old);

        let mut store = Store::open(&path, 0).unwrap();
        let old = store.groups().unwrap().remove(0);
        assert_eq!((old.first_seen, old.count), (5, 7));
        assert_eq!(old.origin, Origin::default());

        // What failed becomes known when the error comes back, and is not forgotten afterwards.
        let origin = Origin {
            program: "/usr/bin/p".to_owned(),
            unit: String::new(),
        };
        let mut writer = store.begin().unwrap();
        writer.add(&old.key, &origin, 8, 8).unwrap();
        writer.add(&old.key, &Origin::default(), 9, 9).unwrap();
        writer.finish(9).unwrap();
        let new = Store::open(&path, 9).unwrap().groups().unwrap().remove(0);
        assert_eq!((new.origin, new.count), (origin, 9));
        assert!(Store::delete(&path).unwrap());
    }
}
