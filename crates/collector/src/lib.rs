//! Reads the system and keeps the history. It only writes to its own folder.

mod analysis;
mod boots;
mod collect;
mod identity;
mod journal;
mod lines;
mod origins;
mod packages;
pub mod pacman_log;
mod retention;
mod schema;
mod store;
mod theme;
mod units;

use std::{fmt, io};

pub use analysis::{Analysis, analyze};
pub use collect::{Collected, collect};
use identity::package_redactor;
pub use identity::{hide, redactor, system_name};
use origins::origins;
pub use pacman_log::parse_time;
pub use store::{Store, Summary, default_path};
pub use theme::{save_theme, saved_theme};
pub use units::timer_enabled;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Database(rusqlite::Error),
    /// A file is over the size limit.
    TooLarge {
        megabytes: u64,
    },
    /// The history was written by a newer version of Verify.
    NewerHistory,
    /// A system program could not be run.
    NotStarted {
        name: &'static str,
        error: io::Error,
    },
    /// A system program answered something Verify does not understand.
    Unreadable {
        name: &'static str,
    },
    /// The system did not say who is running Verify, so their name could not be hidden.
    UnknownPerson,
    /// A system program answered with an error.
    Failed {
        name: &'static str,
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Database(error) => write!(f, "database: {error}"),
            Self::TooLarge { megabytes } => write!(f, "over {megabytes} MB"),
            Self::NewerHistory => f.write_str("history from a newer version"),
            Self::NotStarted { name, error } => write!(f, "{name}: {error}"),
            Self::Unreadable { name } => write!(f, "{name}: unreadable answer"),
            Self::UnknownPerson => f.write_str("unknown user"),
            Self::Failed { name, message } => write!(f, "{name}: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
