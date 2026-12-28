//! Shows the report before copying it. What is copied is exactly what is shown.

use std::rc::Rc;

use gtk::prelude::*;
use verify_words::{Lang, report};

use crate::source::{Loaded, ask, cleaner};
use crate::widgets::{button, column, pad, row, text};

/// A window over the main one: its content and the place for more buttons beside the closing one.
pub fn dialog(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    close: &str,
) -> (gtk::Window, gtk::Box, gtk::Box) {
    let owner = parent.root().and_downcast::<gtk::Window>();
    let window = gtk::Window::builder()
        .title(title)
        .modal(true)
        .default_width(560)
        .destroy_with_parent(true)
        .build();
    window.set_transient_for(owner.as_ref());
    let all = column(14);
    pad(&all, 20);
    all.append(&text(title, &["heading"]));
    let content = column(14);
    content.set_vexpand(true);
    all.append(&content);
    let buttons = row(8);
    buttons.set_halign(gtk::Align::End);
    let closing = button(None, close, &[]);
    buttons.append(&closing);
    all.append(&buttons);
    window.set_child(Some(&all));
    let weak = window.downgrade();
    closing.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
    let keys = gtk::EventControllerKey::new();
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            if let Some(window) = weak.upgrade() {
                window.close();
            }
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    window.add_controller(keys);
    (window, content, buttons)
}

pub fn open(parent: &gtk::Button, lang: Lang, loaded: Rc<Loaded>) {
    let title = lang.pick("Report to share", "Relatório para compartilhar");
    let (window, content, buttons) = dialog(parent, title, lang.pick("Close", "Fechar"));
    window.set_default_size(740, 580);
    window.present();
    ask(cleaner, move |hide| {
        let hide = match hide {
            Ok(hide) => hide,
            Err(cause) => return content.append(&text(&cause.text(lang), &[])),
        };
        let written = report::build(lang, &loaded.analysis, &hide);
        let shown = gtk::TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(10)
            .bottom_margin(10)
            .left_margin(10)
            .right_margin(10)
            .build();
        shown.buffer().set_text(&written);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&shown)
            .vexpand(true)
            .css_classes(["panel"])
            .build();
        content.append(&scroll);
        content.append(&text(report::notice(lang), &["body", "muted"]));
        let result = text("", &["body"]);
        content.append(&result);
        let copy = button(
            Some("edit-copy-symbolic"),
            lang.pick("Copy", "Copiar"),
            &["primary"],
        );
        buttons.append(&copy);
        copy.connect_clicked(move |copy| {
            copy.clipboard().set_text(&written);
            result.set_text(lang.pick("Report copied.", "Relatório copiado."));
        });
    });
}
