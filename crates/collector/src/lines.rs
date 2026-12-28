//! Reads lines with a maximum size, so abnormal input cannot exhaust the memory.

use std::io::{self, BufRead, Read};

pub const MAX_LINE: u64 = 64 * 1024;

pub enum Line {
    Text(String),
    /// It was over the limit and was skipped.
    TooLong,
}

/// Returns `None` at the end. Bytes outside UTF-8 are replaced, not refused.
pub fn next_line(reader: &mut impl BufRead) -> io::Result<Option<Line>> {
    let mut line = Vec::new();
    let size = reader
        .by_ref()
        .take(MAX_LINE)
        .read_until(b'\n', &mut line)?;
    if size == 0 {
        return Ok(None);
    }
    if size as u64 == MAX_LINE && !line.ends_with(b"\n") {
        reader.skip_until(b'\n')?;
        return Ok(Some(Line::TooLong));
    }
    let text = String::from_utf8_lossy(&line);
    Ok(Some(Line::Text(
        text.trim_end_matches(['\r', '\n']).to_owned(),
    )))
}
