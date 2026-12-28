//! Reads the pacman log with limits, so an abnormal file cannot exhaust the memory.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use verify_core::pacman::{History, HistoryBuilder};

/// A real log grows a few megabytes a year.
const MAX_LOG: u64 = 64 * 1024 * 1024;
const MAX_LINE: u64 = 64 * 1024;

pub fn read(path: &Path) -> io::Result<History> {
    read_from(File::open(path)?, MAX_LOG)
}

fn read_from(source: impl Read, max: u64) -> io::Result<History> {
    let mut reader = BufReader::new(source.take(max + 1));
    let mut builder = HistoryBuilder::default();
    let mut line = Vec::new();

    loop {
        line.clear();
        let size = reader
            .by_ref()
            .take(MAX_LINE)
            .read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        if size as u64 == MAX_LINE && !line.ends_with(b"\n") {
            reader.skip_until(b'\n')?;
            builder.push_unknown();
        } else {
            // Package scripts may write bytes outside UTF-8 to the log.
            builder.push_line(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']));
        }
    }

    // Cutting it silently would hide the most recent changes of all.
    if reader.get_ref().limit() == 0 {
        let message = format!("the file is over the {} MB limit", max / (1024 * 1024));
        return Err(io::Error::new(io::ErrorKind::FileTooLarge, message));
    }
    Ok(builder.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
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
}
