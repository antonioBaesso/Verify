//! What surrounds every page: the sidebar and the line at the bottom.

use std::path::PathBuf;

use gtk::prelude::*;
use verify_collector::system_name;
use verify_words::Lang;

use crate::source::Context;
use crate::theme::{Mode, Theme};
use crate::widgets::{caption, choices, column, line, pad, pulse, row, short, text};
use crate::{ID, data_page, errors_page, history_page};

pub fn open(app: &gtk::Application, lang: Lang, log: PathBuf) -> gtk::ApplicationWindow {
    let theme = Theme::install();
    let context = Context { lang, log };
    let stack = gtk::Stack::builder().hexpand(true).vexpand(true).build();
    let places = [
        lang.pick("Errors", "Erros"),
        lang.pick("History", "Histórico"),
        lang.pick("Local data", "Dados locais"),
    ];
    let (errors, errors_page) = errors_page::build(context.clone());
    let (history, history_page) = history_page::build(context);
    let (themes, follow_system) = themes(lang, theme.clone());
    let data = data_page::build(lang, move || {
        errors_page.forget();
        history_page.forget();
        theme.forget();
        follow_system.set_active(true);
    });
    stack.add_named(&errors, Some(places[0]));
    stack.add_named(&history, Some(places[1]));
    stack.add_named(&data, Some(places[2]));

    let middle = row(0);
    middle.append(&sidebar(lang, places, &stack, &themes));
    middle.append(&stack);
    let all = column(0);
    all.append(&middle);
    all.append(&line());
    all.append(&bottom(lang));
    gtk::ApplicationWindow::builder()
        .application(app)
        .title("Verify")
        .icon_name(ID)
        .default_width(1120)
        .default_height(760)
        .child(&all)
        .build()
}

fn sidebar(
    lang: Lang,
    places: [&'static str; 3],
    stack: &gtk::Stack,
    themes: &gtk::Box,
) -> gtk::Box {
    let side = column(4);
    side.add_css_class("side");
    let inside = column(4);
    pad(&inside, 13);
    inside.set_width_request(192);
    inside.set_vexpand(true);

    let logo = gtk::CenterBox::builder().css_classes(["logo"]).build();
    let mark = pulse(21);
    mark.add_css_class("accent");
    logo.set_center_widget(Some(&mark));
    let names = column(0);
    names.append(&text("Verify", &["heading"]));
    let tagline = lang.pick("System health", "Saúde do sistema");
    names.append(&text(tagline, &["small", "muted"]));
    let top = row(11);
    top.set_margin_start(6);
    top.set_margin_bottom(20);
    top.append(&logo);
    top.append(&names);
    inside.append(&top);

    let title = caption(lang.pick("System overview", "Visão do sistema"));
    title.set_margin_start(10);
    title.set_margin_bottom(6);
    inside.append(&title);
    let pages = stack.clone();
    let buttons = choices(&places.map(str::to_owned), "place", move |index| {
        pages.set_visible_child_name(places[index]);
    });
    let icons = [
        None,
        Some("document-open-recent-symbolic"),
        Some("drive-harddisk-symbolic"),
    ];
    for ((button, name), icon) in buttons.iter().zip(places).zip(icons) {
        let content = row(10);
        match icon {
            Some(icon) => content.append(&gtk::Image::from_icon_name(icon)),
            None => content.append(&pulse(16)),
        }
        content.append(&text(name, &[]));
        button.set_child(Some(&content));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        inside.append(button);
    }

    let space = column(0);
    space.set_vexpand(true);
    inside.append(&space);
    inside.append(themes);
    side.append(&inside);
    side
}

/// The choice of the theme, and its button to follow the system.
fn themes(lang: Lang, theme: Theme) -> (gtk::Box, gtk::ToggleButton) {
    let card = column(8);
    card.add_css_class("raised");
    card.append(&text(lang.pick("Theme", "Tema"), &["body", "strong"]));
    let names = [
        lang.pick("System", "Sistema"),
        lang.pick("Light", "Claro"),
        lang.pick("Dark", "Escuro"),
    ];
    let buttons = row(3);
    let modes = [Mode::System, Mode::Light, Mode::Dark];
    let chosen = theme.mode();
    let all = choices(&names.map(str::to_owned), "pill", move |index| {
        // Showing what was already chosen is not a new choice.
        if theme.mode() != modes[index]
            && let Err(error) = theme.choose(modes[index])
        {
            // The window already shows it, so this is no reason to interrupt.
            let label = lang.pick("Theme not saved", "Tema não salvo");
            eprintln!("verify-app: {label}: {error}");
        }
    });
    for (button, mode) in all.iter().zip(modes) {
        button.set_active(mode == chosen || button.is_active());
        buttons.append(button);
    }
    card.append(&buttons);
    (card, all[0].clone())
}

fn bottom(lang: Lang) -> gtk::Box {
    let bottom = row(8);
    bottom.add_css_class("status");
    let promise = lang.pick(
        "Read only · No network access",
        "Somente leitura · Sem acesso à rede",
    );
    let promise = short(promise, &["small", "muted"]);
    promise.set_hexpand(true);
    bottom.append(&promise);
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let names: Vec<_> = [system_name(), desktop].into_iter().flatten().collect();
    bottom.append(&short(&names.join("  /  "), &["small", "muted"]));
    bottom
}
