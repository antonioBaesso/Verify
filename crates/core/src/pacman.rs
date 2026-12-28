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

/// Monta o histórico linha a linha, sem precisar do log inteiro na memória.
/// Linhas desconhecidas são contadas e não interrompem a leitura.
#[derive(Default)]
pub struct HistoryBuilder {
    history: History,
    open: Option<Transaction>,
}

impl HistoryBuilder {
    pub fn push_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let Some((time, event)) = parse_line(line) else {
            return self.push_unknown();
        };
        match event {
            Event::Started => {
                // Se a anterior continua aberta, o log não registrou o fim dela.
                let previous = self.open.replace(begin(time));
                self.history.transactions.extend(previous);
            }
            Event::Changed(change) => {
                // Sem início registrado (log cortado), a mudança não pode sumir.
                let transaction = self.open.get_or_insert_with(|| begin(time));
                transaction.changes.push(change);
            }
            Event::Completed | Event::Failed => match self.open.take() {
                Some(mut transaction) => {
                    transaction.completed = matches!(event, Event::Completed);
                    self.history.transactions.push(transaction);
                }
                None => self.push_unknown(),
            },
            Event::Irrelevant => {}
        }
    }

    /// Conta uma linha que nem chegou a ser lida, por ser grande demais.
    pub fn push_unknown(&mut self) {
        self.history.unknown_lines += 1;
    }

    pub fn finish(mut self) -> History {
        self.history.transactions.extend(self.open);
        self.history
    }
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
    if !is_time(time) {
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

// Estes textos vão para o terminal. Um log adulterado poderia trazer sequências de controle ou
// caracteres invisíveis, então só passa o que o pacman realmente escreve.
fn is_time(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || "-+:T ".contains(c))
}

fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_graphic())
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
    if !is_plain(package) {
        return None;
    }
    let version = || is_plain(detail).then(|| detail.to_owned());
    let versions = || {
        let (from, to) = detail.split_once(" -> ")?;
        (is_plain(from) && is_plain(to)).then(|| (from.to_owned(), to.to_owned()))
    };
    let action = match verb {
        "installed" => Action::Installed {
            version: version()?,
        },
        "reinstalled" => Action::Reinstalled {
            version: version()?,
        },
        "removed" => Action::Removed {
            version: version()?,
        },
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

    fn parse_log(log: &str) -> History {
        let mut builder = HistoryBuilder::default();
        log.lines().for_each(|line| builder.push_line(line));
        builder.finish()
    }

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

    #[test]
    fn recusa_caracteres_que_enganam_o_terminal() {
        for ruim in ["a\u{1b}[31m", "a\rb", "a\u{7}", "a\u{202e}b", "a b"] {
            for mensagem in [
                format!("installed {ruim} (1-1)"),
                format!("removed a ({ruim})"),
                format!("upgraded a (1-1 -> {ruim})"),
            ] {
                let history = parse_log(&alpm(&[&mensagem]));
                assert!(history.transactions.is_empty(), "{mensagem:?}");
                assert_eq!(history.unknown_lines, 1, "{mensagem:?}");
            }
        }
        let history = parse_log("[2026\u{1b}[2J] [ALPM] installed a (1-1)\n");
        assert_eq!((history.transactions.len(), history.unknown_lines), (0, 1));
    }
}
