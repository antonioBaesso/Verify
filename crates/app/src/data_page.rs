//! Local data: what is kept, where, and how to delete it.

use std::rc::Rc;

use gtk::prelude::*;
use verify_core::errors::RETENTION;
use verify_words::Lang;

use crate::details::when;
use crate::report_dialog::dialog;
use crate::source::{Data, Problem, Turn, ask, data, delete};
use crate::widgets::{
    button, clear, column, field, inset, line, notice, pad, page, panel, problem, reading, row,
    side_by_side, tag, text, value,
};

struct DataPage {
    lang: Lang,
    turn: Turn,
    body: gtk::Box,
    /// The answer to the last deletion.
    result: gtk::Label,
    on_delete: Box<dyn Fn()>,
}

/// `on_delete` is called when the history no longer exists.
pub fn build(lang: Lang, on_delete: impl Fn() + 'static) -> gtk::ScrolledWindow {
    let (root, _, content) = page(
        lang.pick("Privacy", "Privacidade"),
        lang.pick("Local data", "Dados locais"),
        lang.pick(
            "See where Verify keeps the history and whether errors are collected in the background.",
            "Veja onde o Verify guarda o histórico e se os erros são coletados em segundo plano.",
        ),
    );
    let this = Rc::new(DataPage {
        lang,
        turn: Turn::default(),
        body: column(18),
        result: text("", &["body"]),
        on_delete: Box::new(on_delete),
    });
    content.append(&this.body);
    content.append(&kept(lang));
    // Outside what is read: a damaged history must also be easy to delete.
    content.append(&this.deletion());
    this.result.set_visible(false);
    content.append(&this.result);
    root.connect_map(move |_| this.load());
    root
}

impl DataPage {
    fn load(self: &Rc<Self>) {
        let turn = self.turn.start();
        clear(&self.body);
        self.body.append(&reading(self.lang));
        let page = self.clone();
        ask(data, move |answer| {
            if page.turn.is_current(turn) {
                page.answer(answer);
            }
        });
    }

    fn answer(self: &Rc<Self>, answer: Result<Data, Problem>) {
        clear(&self.body);
        let cause = match answer {
            Ok(data) => {
                let storage = storage(self.lang, &data);
                let collection = collection(self.lang, data.timer);
                self.body
                    .append(&side_by_side(&storage, &collection, (1, 1)));
                data.summary.err()
            }
            Err(cause) => Some(cause),
        };
        if let Some(cause) = cause {
            let page = self.clone();
            let problem = problem(self.lang, &cause.text(self.lang), move || page.load());
            self.body.append(&problem);
        }
    }

    fn deletion(self: &Rc<Self>) -> gtk::Box {
        let lang = self.lang;
        let (panel, content) = (panel(), row(16));
        pad(&content, 14);
        let texts = column(4);
        texts.set_hexpand(true);
        texts.append(&text(
            lang.pick("Delete local data", "Excluir dados locais"),
            &["strong"],
        ));
        texts.append(&text(
            lang.pick(
                "Deletes the history of Verify, the reading position and the chosen theme. It does not delete the journal of the system.",
                "Apaga o histórico do Verify, a posição de leitura e o tema escolhido. Não apaga o journal do sistema.",
            ),
            &["body", "muted"],
        ));
        content.append(&texts);
        let name = lang.pick("Delete history…", "Excluir histórico…");
        let delete = button(Some("user-trash-symbolic"), name, &["danger"]);
        content.append(&delete);
        panel.append(&content);
        let page = self.clone();
        delete.connect_clicked(move |button| page.confirm(button));
        panel
    }

    fn confirm(self: &Rc<Self>, parent: &gtk::Button) {
        let lang = self.lang;
        let title = lang.pick("Delete the history?", "Excluir o histórico?");
        let (window, content, buttons) = dialog(parent, title, lang.pick("Cancel", "Cancelar"));
        content.append(&text(
            lang.pick(
                "This cannot be undone. The next collection imports again what the journal still has: when you open Errors or History, or within an hour if the automatic collection is on. To turn it off first:",
                "Isso não pode ser desfeito. A próxima coleta importa de novo o que o journal ainda tiver: quando você abrir Erros ou Histórico, ou em até uma hora se a coleta automática estiver ativada. Para desativar antes:",
            ),
            &[],
        ));
        content.append(&value(&timer_command("disable"), &["mono"]));
        let name = lang.pick("Delete history", "Excluir histórico");
        let sure = button(Some("user-trash-symbolic"), name, &["danger"]);
        buttons.append(&sure);
        let page = self.clone();
        let weak = window.downgrade();
        sure.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                window.close();
            }
            let page = page.clone();
            page.result.set_text(lang.pick("Deleting…", "Excluindo…"));
            page.result.set_visible(true);
            // Closing the window now must not lose what the person asked for.
            let running = gtk::gio::Application::default().map(|app| app.hold());
            ask(delete, move |answer| {
                if answer.is_ok() {
                    (page.on_delete)();
                }
                page.result.set_text(&match answer {
                    Ok(true) => lang
                        .pick("History deleted.", "Histórico excluído.")
                        .to_owned(),
                    Ok(false) => lang
                        .pick(
                            "There was nothing to delete.",
                            "Não havia nada para excluir.",
                        )
                        .to_owned(),
                    Err(cause) => cause.text(lang),
                });
                page.load();
                drop(running);
            });
        });
        window.present();
    }
}

fn timer_command(verb: &str) -> String {
    format!("systemctl --user {verb} --now verify-collect.timer")
}

fn card(icon: &str, title: &str, info: &str, badge: Option<&gtk::Label>) -> (gtk::Box, gtk::Box) {
    let (panel, content) = (panel(), column(9));
    pad(&content, 15);
    let top = row(9);
    let image = gtk::Image::from_icon_name(icon);
    image.add_css_class("accent");
    top.append(&image);
    let title = text(title, &["heading"]);
    title.set_hexpand(true);
    top.append(&title);
    if let Some(badge) = badge {
        top.append(badge);
    }
    content.append(&top);
    content.append(&text(info, &["body", "muted"]));
    content.append(&line());
    panel.append(&content);
    (panel, content)
}

fn storage(lang: Lang, data: &Data) -> gtk::Box {
    let (panel, content) = card(
        "drive-harddisk-symbolic",
        lang.pick("Local storage", "Armazenamento local"),
        lang.pick(
            "The history stays on this computer and only you can read it.",
            "O histórico fica neste computador e só você pode lê-lo.",
        ),
        None,
    );
    let days = RETENTION / (24 * 60 * 60);
    let days = format!("{days} {}", lang.pick("days", "dias"));
    content.append(&field(lang.pick("Kept for", "Retenção"), &days));
    if let Ok(summary) = &data.summary {
        let never = || lang.pick("never", "nunca").to_owned();
        let time = |time: Option<i64>| time.map_or_else(never, |time| when(lang, time));
        let summary = summary.as_ref();
        for (name, content_of) in [
            (
                lang.pick("Different errors", "Erros distintos"),
                summary.map_or(0, |summary| summary.groups).to_string(),
            ),
            (
                lang.pick("Starts of the computer", "Inicializações do computador"),
                summary.map_or(0, |summary| summary.boots).to_string(),
            ),
            (
                lang.pick("History since", "Histórico desde"),
                time(summary.and_then(|summary| summary.history_start)),
            ),
            (
                lang.pick("Last collection", "Última coleta"),
                time(summary.and_then(|summary| summary.last_collection)),
            ),
        ] {
            content.append(&field(name, &content_of));
        }
    }
    let place = inset(lang.pick("Place of the database", "Local do banco"));
    place.append(&value(&data.path, &["mono"]));
    content.append(&place);
    panel
}

fn collection(lang: Lang, timer: Option<bool>) -> gtk::Box {
    let on = timer == Some(true);
    let badge = match timer {
        Some(true) => tag(lang.pick("On", "Ativada"), "accent"),
        Some(false) => tag(lang.pick("Off", "Desativada"), "known"),
        None => tag(lang.pick("Unknown", "Desconhecida"), "known"),
    };
    let (panel, content) = card(
        "document-open-recent-symbolic",
        lang.pick("Automatic collection", "Coleta automática"),
        lang.pick(
            "The collection every hour is optional and starts turned off.",
            "A coleta de hora em hora é opcional e vem desativada.",
        ),
        Some(&badge),
    );
    content.append(&field(
        lang.pick("Frequency when on", "Frequência quando ativada"),
        lang.pick("Every hour", "A cada hora"),
    ));
    content.append(&field(
        lang.pick("Scheduler", "Agendador"),
        lang.pick("systemd of the user", "systemd do usuário"),
    ));
    let (name, info, verb) = match on {
        true => (
            lang.pick("With the collection on", "Com a coleta ativada"),
            lang.pick(
                "The history is updated even with Verify closed. To turn it off, run:",
                "O histórico é atualizado mesmo com o Verify fechado. Para desativar, rode:",
            ),
            "disable",
        ),
        false => (
            lang.pick("With the collection off", "Com a coleta desativada"),
            lang.pick(
                "The history is only updated when you open Errors or History. To turn it on, run:",
                "O histórico só é atualizado quando você abre Erros ou Histórico. Para ativar, rode:",
            ),
            "enable",
        ),
    };
    let command = inset(name);
    command.append(&text(info, &["body", "muted"]));
    command.append(&value(&timer_command(verb), &["mono"]));
    content.append(&command);
    panel
}

fn kept(lang: Lang) -> gtk::Box {
    let lines = lang.pick(
        [
            "Equal errors are grouped. Verify keeps only the first line and removes the names of the user and of the computer, personal paths, emails, IPs and other numbers in known formats.",
            "It also keeps the path of the program or the unit that failed, when the computer started (with its boot identifier and kernel), how far it has read the journal, and the theme you chose, which stays until you go back to System or delete the data.",
            "Wi-Fi names, names of other people and passwords typed in the wrong place may still appear.",
        ],
        [
            "Erros iguais são agrupados. O Verify guarda só a primeira linha e remove nomes de usuário e do computador, caminhos pessoais, e-mails, IPs e outros números em formatos conhecidos.",
            "Também guarda o caminho do programa ou a unidade que falhou, quando o computador iniciou (com o identificador da inicialização e o kernel), até onde leu o journal e o tema que você escolheu, que fica até você voltar para Sistema ou excluir os dados.",
            "Nomes de Wi-Fi, nomes de outras pessoas e senhas digitadas no lugar errado ainda podem aparecer.",
        ],
    );
    notice(
        "security-high-symbolic",
        lang.pick("What is kept", "O que é guardado"),
        &lines.map(str::to_owned),
    )
}
