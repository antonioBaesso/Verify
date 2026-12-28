//! Tables of the history, and how an older file becomes the current one.

use rusqlite::Transaction;

use crate::{Error, Result};

const SCHEMA: i64 = 3;

pub const SCHEMA_1: &str = "
    CREATE TABLE errors(
        source INTEGER NOT NULL, program TEXT NOT NULL, unit TEXT NOT NULL, text TEXT NOT NULL,
        first_seen INTEGER NOT NULL, last_seen INTEGER NOT NULL, count INTEGER NOT NULL,
        PRIMARY KEY(source, program, unit, text)) WITHOUT ROWID;
    CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE INDEX errors_unit ON errors(unit);
    PRAGMA user_version = 1;";
/// What failed, to find the package behind the error.
const SCHEMA_2: &str = "
    ALTER TABLE errors ADD COLUMN failed_program TEXT NOT NULL DEFAULT '';
    ALTER TABLE errors ADD COLUMN failed_unit TEXT NOT NULL DEFAULT '';
    PRAGMA user_version = 2;";
/// Starts of the computer. The identifier is only there to not count one twice.
const SCHEMA_3: &str = "
    CREATE TABLE boots(id TEXT PRIMARY KEY, start INTEGER NOT NULL, kernel TEXT NOT NULL) WITHOUT ROWID;
    PRAGMA user_version = 3;";

/// The version is read inside the transaction: the timer may be updating the file too.
pub fn update(file: &Transaction) -> Result<()> {
    let version: i64 = file.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA {
        return Err(Error::NewerHistory);
    }
    let steps = [SCHEMA_1, SCHEMA_2, SCHEMA_3];
    for step in steps.iter().skip(usize::try_from(version).unwrap_or(0)) {
        file.execute_batch(step)?;
    }
    Ok(())
}
