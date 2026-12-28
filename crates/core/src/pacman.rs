//! Interpreta o `pacman.log` e agrupa as mudanças por transação.

/// O que aconteceu com um pacote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Installed { version: String },
    Reinstalled { version: String },
    Removed { version: String },
    Upgraded { from: String, to: String },
    Downgraded { from: String, to: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub package: String,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    /// Data e hora da primeira linha da transação, como está no log.
    pub started_at: String,
    /// Falso se ela falhou, foi interrompida ou o log não mostra o fim.
    pub completed: bool,
    pub changes: Vec<Change>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct History {
    /// Na ordem do log, da mais antiga para a mais recente.
    pub transactions: Vec<Transaction>,
    /// Linhas que o Verify não soube interpretar.
    pub unknown_lines: usize,
}

enum Event {
    Started,
    Completed,
    Failed,
    Changed(Change),
    /// Linha conhecida que não altera o histórico, como hooks e avisos.
    Irrelevant,
}

/// Lê o texto do log. Linhas desconhecidas são contadas e não interrompem a leitura.
pub fn parse_log(log: &str) -> History {
    let mut history = History::default();
    let mut open: Option<Transaction> = None;

    for line in log.lines().filter(|line| !line.trim().is_empty()) {
        let Some((time, event)) = parse_line(line) else {
            history.unknown_lines += 1;
            continue;
        };
        match event {
            Event::Started => {
                // Se a anterior continua aberta, o log não registrou o fim dela.
                history.transactions.extend(open.replace(begin(time)));
            }
            Event::Changed(change) => {
                // Sem início registrado (log cortado), a mudança não pode sumir.
                open.get_or_insert_with(|| begin(time)).changes.push(change);
            }
            Event::Completed | Event::Failed => match open.take() {
                Some(mut transaction) => {
                    transaction.completed = matches!(event, Event::Completed);
                    history.transactions.push(transaction);
                }
                None => history.unknown_lines += 1,
            },
            Event::Irrelevant => {}
        }
    }

    history.transactions.extend(open);
    history
}

fn begin(time: &str) -> Transaction {
    Transaction {
        started_at: time.to_owned(),
        completed: false,
        changes: Vec::new(),
    }
}

fn parse_line(line: &str) -> Option<(&str, Event)> {
    let (time, rest) = line.strip_prefix('[')?.split_once("] [")?;
    if !time.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (source, message) = rest.split_once(']')?;
    let event = match source {
        "ALPM" => parse_message(message.trim_start())?,
        "PACMAN" | "ALPM-SCRIPTLET" => Event::Irrelevant,
        _ => return None,
    };
    Some((time, event))
}

fn parse_message(message: &str) -> Option<Event> {
    match message {
        "transaction started" => return Some(Event::Started),
        "transaction completed" => return Some(Event::Completed),
        "transaction failed" | "transaction interrupted" => return Some(Event::Failed),
        _ => {}
    }

    let (verb, rest) = message.split_once(' ')?;
    if matches!(verb, "running" | "warning:" | "error:") {
        return Some(Event::Irrelevant);
    }

    let (package, detail) = rest.split_once(" (")?;
    let detail = detail.strip_suffix(')')?;
    let version = || detail.to_owned();
    let versions = || {
        let (from, to) = detail.split_once(" -> ")?;
        Some((from.to_owned(), to.to_owned()))
    };
    let action = match verb {
        "installed" => Action::Installed { version: version() },
        "reinstalled" => Action::Reinstalled { version: version() },
        "removed" => Action::Removed { version: version() },
        "upgraded" => versions().map(|(from, to)| Action::Upgraded { from, to })?,
        "downgraded" => versions().map(|(from, to)| Action::Downgraded { from, to })?,
        _ => return None,
    };
    Some(Event::Changed(Change {
        package: package.to_owned(),
        action,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monta um log a partir das mensagens do ALPM.
    fn alpm(messages: &[&str]) -> String {
        messages
            .iter()
            .map(|m| format!("[2026-12-27T17:30:45-0300] [ALPM] {m}\n"))
            .collect()
    }

    #[test]
    fn le_cada_tipo_de_mudanca() {
        let history = parse_log(&alpm(&[
            "transaction started",
            "installed a (1.0-1)",
            "reinstalled b (2.0-1)",
            "removed c (1:3.0-1)",
            "upgraded d (4.0-1 -> 4.1-1)",
            "downgraded e (5.1-1 -> 5.0-1)",
            "transaction completed",
        ]));

        let actions: Vec<_> = history.transactions[0]
            .changes
            .iter()
            .map(|c| (c.package.as_str(), c.action.clone()))
            .collect();
        let s = String::from;
        assert_eq!(
            actions,
            [
                (
                    "a",
                    Action::Installed {
                        version: s("1.0-1")
                    }
                ),
                (
                    "b",
                    Action::Reinstalled {
                        version: s("2.0-1")
                    }
                ),
                (
                    "c",
                    Action::Removed {
                        version: s("1:3.0-1")
                    }
                ),
                (
                    "d",
                    Action::Upgraded {
                        from: s("4.0-1"),
                        to: s("4.1-1")
                    }
                ),
                (
                    "e",
                    Action::Downgraded {
                        from: s("5.1-1"),
                        to: s("5.0-1")
                    }
                ),
            ]
        );
        assert!(history.transactions[0].completed);
        assert_eq!(history.unknown_lines, 0);
    }

    #[test]
    fn falha_interrupcao_e_fim_ausente_ficam_incompletos() {
        let history = parse_log(&alpm(&[
            "transaction started",
            "transaction failed",
            "transaction started",
            "transaction interrupted",
            "transaction started",
            "installed a (1-1)",
            "transaction started",
            "transaction completed",
            "transaction started",
        ]));

        let completed: Vec<_> = history.transactions.iter().map(|t| t.completed).collect();
        assert_eq!(completed, [false, false, false, true, false]);
        assert_eq!(history.transactions[2].changes.len(), 1);
    }

    #[test]
    fn mudanca_sem_inicio_nao_se_perde() {
        let history = parse_log(&alpm(&["installed a (1-1)", "transaction completed"]));
        assert_eq!(history.transactions.len(), 1);
        assert_eq!(history.transactions[0].changes.len(), 1);
    }

    #[test]
    fn linha_desconhecida_e_contada_sem_parar_a_leitura() {
        let log = format!(
            "texto solto\n[\n[x] [ALPM] installed a (1-1)\n{}",
            alpm(&[
                "transaction completed",
                "transaction started",
                "teleported a (1-1)",
                "upgraded b (sem seta)",
                "installed c (1-1)",
                "transaction completed",
            ])
        );
        let history = parse_log(&log);
        assert_eq!(history.unknown_lines, 6);
        assert_eq!(history.transactions.len(), 1);
        assert_eq!(history.transactions[0].changes[0].package, "c");
    }

    #[test]
    fn hooks_avisos_e_scriptlets_nao_contam_como_desconhecidos() {
        let log = "[2026-12-27T17:30:45-0300] [PACMAN] Running 'pacman -Syu'\n\
                   [2026-12-27T17:30:45-0300] [ALPM] running 'x.hook'...\n\
                   [2026-12-27T17:30:45-0300] [ALPM] warning: algo (x)\n\
                   [2026-12-27T17:30:45-0300] [ALPM-SCRIPTLET] ==> root: 296\n\
                   [2026-12-27T17:30:45-0300] [ALPM-SCRIPTLET] \n";
        assert_eq!(parse_log(log), History::default());
    }

    #[test]
    fn aceita_a_data_dos_logs_antigos() {
        let history = parse_log("[2018-03-01 09:15] [ALPM] installed a (1-1)\n");
        assert_eq!(history.transactions[0].started_at, "2018-03-01 09:15");
    }
}
