//! Lê o log do pacman com limites, para um arquivo anormal não esgotar a memória.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use verify_core::pacman::{History, HistoryBuilder};

/// Um log real cresce poucos megabytes por ano.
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
            // Scripts de pacotes podem gravar bytes fora do UTF-8 no log.
            builder.push_line(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']));
        }
    }

    // Cortar em silêncio esconderia justamente as mudanças mais recentes.
    if reader.get_ref().limit() == 0 {
        let message = format!("o arquivo passa do limite de {} MB", max / (1024 * 1024));
        return Err(io::Error::new(io::ErrorKind::FileTooLarge, message));
    }
    Ok(builder.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSTALLED: &str = "[2026-01-01T10:00:00-0300] [ALPM] installed a (1-1)\n";

    #[test]
    fn linha_gigante_e_contada_e_a_leitura_continua() {
        let log = format!("{}\n{INSTALLED}", "x".repeat(3 * MAX_LINE as usize));
        let history = read_from(log.as_bytes(), MAX_LOG).unwrap();
        assert_eq!(history.unknown_lines, 1);
        assert_eq!(history.transactions.len(), 1);
    }

    #[test]
    fn arquivo_no_limite_passa_e_acima_dele_falha() {
        let size = INSTALLED.len() as u64;
        assert!(read_from(INSTALLED.as_bytes(), size).is_ok());
        let error = read_from(INSTALLED.as_bytes(), size - 1).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
    }

    #[test]
    fn bytes_fora_do_utf8_nao_interrompem() {
        let log = [
            b"[2026-01-01T10:00:00-0300] [ALPM-SCRIPTLET] \xff\r\n",
            INSTALLED.as_bytes(),
        ]
        .concat();
        let history = read_from(log.as_slice(), MAX_LOG).unwrap();
        assert_eq!((history.unknown_lines, history.transactions.len()), (0, 1));
    }
}
