//! Reads the pacman log with limits, so an abnormal file cannot exhaust the memory.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use verify_core::pacman::{History, HistoryBuilder};

use crate::lines::{Line, next_line};
use crate::{Error, Result};

/// A real log grows a few megabytes a year.
const MAX_LOG: u64 = 64 * 1024 * 1024;

pub fn read(path: &Path) -> Result<History> {
    read_from(File::open(path)?, MAX_LOG)
}

fn read_from(source: impl Read, max: u64) -> Result<History> {
    let mut reader = BufReader::new(source.take(max + 1));
    let mut builder = HistoryBuilder::default();

    while let Some(line) = next_line(&mut reader)? {
        match line {
            Line::Text(text) => builder.push_line(&text),
            Line::TooLong => builder.push_unknown(),
        }
    }

    // Cutting it silently would hide the most recent changes of all.
    if reader.get_ref().limit() == 0 {
        return Err(Error::TooLarge {
            megabytes: max / (1024 * 1024),
        });
    }
    Ok(builder.finish())
}

/// Accepts the formats of the pacman log and what a person would type.
pub fn parse_time(text: &str) -> Option<i64> {
    if let Ok(time) = Timestamp::strptime("%Y-%m-%dT%H:%M:%S%z", text) {
        return Some(time.as_second());
    }
    let local = DateTime::strptime("%Y-%m-%d %H:%M", text)
        .or_else(|_| {
            Date::strptime("%Y-%m-%d", text).map(|date| date.to_datetime(Time::midnight()))
        })
        .ok()?;
    Some(
        local
            .to_zoned_datetime(TimeZone::system())
            .ok()?
            .timestamp()
            .as_second(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lines::MAX_LINE;

    const INSTALLED: &str = "[2026-01-01T10:00:00-0300] [ALPM] installed a (1-1)\n";

    #[test]
    fn a_giant_line_is_counted_and_reading_goes_on() {
        let log = format!("{}\n{INSTALLED}", "x".repeat(3 * MAX_LINE as usize));
        let history = read_from(log.as_bytes(), MAX_LOG).unwrap();
        assert_eq!(history.unknown_lines, 1);
        assert_eq!(history.transactions.len(), 1);
    }

    #[test]
    fn a_file_at_the_limit_passes_and_above_it_fails() {
        let size = INSTALLED.len() as u64;
        assert!(read_from(INSTALLED.as_bytes(), size).is_ok());
        let error = read_from(INSTALLED.as_bytes(), size - 1).unwrap_err();
        assert!(matches!(error, Error::TooLarge { .. }));
    }

    #[test]
    fn bytes_outside_utf8_do_not_stop_it() {
        let log = [
            b"[2026-01-01T10:00:00-0300] [ALPM-SCRIPTLET] \xff\r\n",
            INSTALLED.as_bytes(),
        ]
        .concat();
        let history = read_from(log.as_slice(), MAX_LOG).unwrap();
        assert_eq!((history.unknown_lines, history.transactions.len()), (0, 1));
    }

    #[test]
    fn reads_the_date_formats() {
        assert_eq!(parse_time("1970-01-02T00:00:00+0000"), Some(86_400));
        assert_eq!(parse_time("1970-01-01T21:00:00-0300"), Some(86_400));
        assert!(parse_time("2026-12-27").unwrap() < parse_time("2026-12-27 10:30").unwrap());
        for bad in ["", "yesterday", "2026-13-01", "2026-12-27 25:00"] {
            assert_eq!(parse_time(bad), None);
        }
    }
}
