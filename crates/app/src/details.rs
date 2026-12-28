//! What appears beside the list when something is selected.

use std::rc::Rc;

use gtk::Align;
use gtk::prelude::*;
use verify_core::errors::ErrorGroup;
use verify_core::pacman::{Action, Change, Transaction};
use verify_core::suspects::{Confidence, Suspect, Suspects};
use verify_words::{Lang, errors, history, suspects};

use crate::widgets::{
    button, caption, column, count, field, inset, line, pad, panel, row, sentence, tag, text, value,
};

/// An update can bring more than a thousand packages.
const STEP: usize = 100;

/// Day and time the way the language writes them.
pub fn when(lang: Lang, seconds: i64) -> String {
    let format = lang.pick("%Y-%m-%d %H:%M", "%d/%m/%Y %H:%M");
    let time = gtk::glib::DateTime::from_unix_local(seconds);
    let text = time.and_then(|time| time.format(format));
    text.map_or_else(|_| "?".to_owned(), |text| text.to_string())
}

/// `is_new` tells if it appeared in the period. Only those have suspects.
pub fn error(lang: Lang, group: &ErrorGroup, is_new: bool, found: Option<&Suspects>) -> gtk::Box {
    let (panel, content) = (panel(), column(9));
    pad(&content, 15);
    let top = row(8);
    top.append(&match is_new {
        true => tag(lang.pick("New", "Novo"), "warning"),
        false => tag(lang.pick("Recurring", "Recorrente"), "known"),
    });
    top.append(&caption(
        lang.pick("Evidence from the journal", "Evidência do journal"),
    ));
    content.append(&top);
    let message = sentence(errors::text(lang, &group.key));
    let title = text(&message, &["heading"]);
    title.set_lines(4);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    content.append(&title);
    for (name, content_of) in [
        (lang.pick("Unit", "Unidade"), group.key.unit.clone()),
        (lang.pick("Program", "Programa"), group.key.program.clone()),
        (
            lang.pick("First seen", "Visto pela primeira vez"),
            when(lang, group.first_seen),
        ),
        (
            lang.pick("Last seen", "Visto pela última vez"),
            when(lang, group.last_seen),
        ),
        (
            lang.pick("Occurrences kept", "Ocorrências guardadas"),
            group.count.to_string(),
        ),
    ] {
        if !content_of.is_empty() {
            content.append(&field(name, &content_of));
        }
    }
    if !group.key.text.is_empty() {
        let first = inset(lang.pick("First line", "Primeira linha"));
        first.append(&value(&group.key.text, &["mono"]));
        content.append(&first);
    }
    content.append(&line());
    content.append(&caption(lang.pick("Suspects", "Suspeitos")));
    let muted = |words: &str| text(words, &["body", "muted"]);
    match found {
        _ if !is_new => content.append(&muted(lang.pick(
            "It already existed before this period, so the change is not suspected.",
            "Já existia antes deste período, então a alteração não é suspeita.",
        ))),
        None => content.append(&muted(lang.pick(
            "It was not possible to look for suspects.",
            "Não foi possível procurar suspeitos.",
        ))),
        Some(found) if found.list.is_empty() => content.append(&muted(suspects::none(lang))),
        Some(found) => {
            for suspect in &found.list {
                content.append(&card(lang, suspect));
            }
            if !found.others.is_empty() {
                content.append(&muted(&suspects::others(lang, found.others.len())));
            }
        }
    }
    panel.append(&content);
    panel
}

fn card(lang: Lang, suspect: &Suspect) -> gtk::Box {
    let card = column(5);
    card.add_css_class("raised");
    let (verb, versions) = history::action(lang, &suspect.change.action);
    card.append(&value(&suspect.change.package, &["strong"]));
    let kind = match suspect.confidence {
        Confidence::High => "warning",
        Confidence::Medium | Confidence::Low => "accent",
    };
    card.append(&tag(suspects::confidence(lang, suspect.confidence), kind));
    card.append(&value(&format!("{versions} ({verb})"), &["mono"]));
    for reason in &suspect.reasons {
        let reason = sentence(&suspects::reason(lang, reason, str::to_owned));
        card.append(&text(&format!("• {reason}"), &["body", "muted"]));
    }
    card
}

fn header(lang: Lang, time: i64, subtitle: &str, badge: &gtk::Label) -> gtk::Box {
    let header = row(12);
    pad(&header, 15);
    let texts = column(4);
    texts.set_hexpand(true);
    texts.append(&text(&when(lang, time), &["heading"]));
    texts.append(&text(subtitle, &["body", "muted"]));
    header.append(&texts);
    header.append(badge);
    header
}

pub fn boot(lang: Lang, time: i64, title: &str, kernel: &str, previous: Option<&str>) -> gtk::Box {
    let panel = panel();
    let badge = tag(lang.pick("Restart", "Reinício"), "accent");
    panel.append(&header(lang, time, title, &badge));
    panel.append(&line());
    let fields = column(8);
    pad(&fields, 15);
    let kernel = match kernel {
        "" => lang.pick("unknown", "desconhecido"),
        kernel => kernel,
    };
    fields.append(&field("Kernel", kernel));
    if let Some(previous) = previous {
        fields.append(&field(
            lang.pick("Kernel before", "Kernel anterior"),
            previous,
        ));
    }
    panel.append(&fields);
    panel
}

pub fn transaction(lang: Lang, time: i64, title: &str, item: &Transaction) -> gtk::Box {
    let panel = panel();
    let badge = match item.completed {
        true => tag(lang.pick("Packages", "Pacotes"), "accent"),
        false => tag(lang.pick("Interrupted", "Interrompida"), "warning"),
    };
    let subtitle = format!("{title} · {}", packages(lang, item.changes.len()));
    panel.append(&header(lang, time, &subtitle, &badge));
    panel.append(&line());
    panel.append(&columns([
        caption(lang.pick("Package", "Pacote")),
        caption(lang.pick("Old version", "Versão anterior")),
        caption(lang.pick("New version", "Versão nova")),
    ]));
    panel.append(&line());
    let rows = column(0);
    panel.append(&rows);
    add_changes(lang, &rows, &Rc::new(item.changes.clone()), 0);
    panel
}

pub fn packages(lang: Lang, number: usize) -> String {
    count(
        number,
        lang.pick("package", "pacote"),
        lang.pick("packages", "pacotes"),
    )
}

/// Shows a part of the list and a button for the next one.
fn add_changes(lang: Lang, rows: &gtk::Box, changes: &Rc<Vec<Change>>, start: usize) {
    for (index, change) in changes.iter().enumerate().skip(start).take(STEP) {
        let (old, new) = match &change.action {
            Action::Installed { version } | Action::Reinstalled { version } => {
                (None, Some(version))
            }
            Action::Removed { version } => (Some(version), None),
            Action::Upgraded { from, to } | Action::Downgraded { from, to } => {
                (Some(from), Some(to))
            }
        };
        let row = columns([
            value(&change.package, &["body"]),
            value(old.map_or("–", String::as_str), &["mono", "muted"]),
            match new {
                Some(new) => value(new, &["mono", "accent"]),
                None => text(history::action(lang, &change.action).0, &["body", "muted"]),
            },
        ]);
        if index % 2 == 0 {
            row.add_css_class("stripe");
        }
        rows.append(&row);
    }
    let next = start + STEP;
    if next < changes.len() {
        let left = changes.len() - next;
        let label = format!("{} ({left})", lang.pick("Show more", "Mostrar mais"));
        let more = button(None, &label, &[]);
        pad(&more, 8);
        more.set_halign(Align::Center);
        let (rows_after, changes) = (rows.downgrade(), changes.clone());
        more.connect_clicked(move |more| {
            if let Some(rows) = rows_after.upgrade() {
                rows.remove(more);
                add_changes(lang, &rows, &changes, next);
            }
        });
        rows.append(&more);
    }
}

fn columns(cells: [gtk::Label; 3]) -> gtk::Box {
    let line = row(12);
    line.set_homogeneous(true);
    line.add_css_class("line");
    for cell in cells {
        line.append(&cell);
    }
    line
}
