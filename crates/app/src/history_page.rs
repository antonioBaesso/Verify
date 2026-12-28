//! History: packages, restarts, kernels and errors in order.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use verify_core::kind;
use verify_core::timeline::{Event, Filter, Item, timeline};
use verify_words::{Lang, errors};

use crate::details::{self, when};
use crate::period::{Period, picker};
use crate::source::{Context, Loaded, Problem, Turn, ask, load};
use crate::widgets::{
    caption, choices, clear, column, count, empty, line, notice, package, pad, page, pages, panel,
    problem, reading, row, sentence, short, side_by_side, text, warnings,
};

const PAGE: usize = 6;
const NEWEST: usize = 10;
/// In days, more than any log goes back.
const EVER: i64 = 100 * 365;
const EN: &[(&str, Option<i64>)] = &[
    ("10 newest", Some(EVER)),
    ("Last 7 days", Some(7)),
    ("Last 30 days", Some(30)),
    ("Last 90 days", Some(90)),
];
const PT: &[(&str, Option<i64>)] = &[
    ("10 mais recentes", Some(EVER)),
    ("Últimos 7 dias", Some(7)),
    ("Últimos 30 dias", Some(30)),
    ("Últimos 90 dias", Some(90)),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    All,
    Packages,
    Boots,
    Errors,
}

pub struct HistoryPage {
    context: Context,
    period: Cell<Period>,
    kind: Cell<Kind>,
    page: Cell<usize>,
    turn: Turn,
    /// If it was asked to load since it was opened or cleared.
    started: Cell<bool>,
    package: gtk::SearchEntry,
    loaded: RefCell<Option<Rc<Loaded>>>,
    body: gtk::Box,
    results: gtk::Box,
}

pub fn build(context: Context) -> (gtk::ScrolledWindow, Rc<HistoryPage>) {
    let lang = context.lang;
    let (root, actions, content) = page(
        lang.pick("Timeline", "Linha do tempo"),
        lang.pick("Update history", "Histórico de atualizações"),
        lang.pick(
            "See what changed in the system, when it restarted and which errors appeared.",
            "Consulte o que mudou no sistema, quando ele reiniciou e quais erros surgiram.",
        ),
    );
    let filter = lang.pick("Filter by package", "Filtrar por pacote");
    let package = gtk::SearchEntry::builder()
        .placeholder_text(filter)
        .valign(gtk::Align::Center)
        .build();
    package.update_property(&[gtk::accessible::Property::Label(filter)]);
    actions.append(&package);
    let this = Rc::new(HistoryPage {
        context,
        period: Cell::new(Period::preset(0, Some(EVER))),
        kind: Cell::new(Kind::All),
        page: Cell::new(0),
        turn: Turn::default(),
        started: Cell::new(false),
        package,
        loaded: RefCell::default(),
        body: column(16),
        results: column(16),
    });
    let page = this.clone();
    actions.append(&picker(lang, lang.pick(EN, PT), true, move |period| {
        page.period.set(period);
        page.load();
    }));
    let name = lang.pick("Refresh", "Atualizar");
    let refresh = gtk::Button::from_icon_name("view-refresh-symbolic");
    refresh.set_tooltip_text(Some(name));
    refresh.update_property(&[gtk::accessible::Property::Label(name)]);
    refresh.set_valign(gtk::Align::Center);
    actions.append(&refresh);
    let page = this.clone();
    refresh.connect_clicked(move |_| page.load());
    let page = this.clone();
    this.package.connect_search_changed(move |_| {
        page.page.set(0);
        page.render();
    });
    content.append(&this.body);
    let page = this.clone();
    root.connect_map(move |_| page.load_if_needed());
    (root, this)
}

impl HistoryPage {
    /// After the history was deleted. The page reads it again when it is shown.
    pub fn forget(&self) {
        self.turn.start();
        self.loaded.replace(None);
        self.started.set(false);
        clear(&self.body);
        clear(&self.results);
    }

    fn load_if_needed(self: &Rc<Self>) {
        if !self.started.get() {
            self.load();
        }
    }

    fn load(self: &Rc<Self>) {
        self.started.set(true);
        let turn = self.turn.start();
        self.loaded.replace(None);
        self.page.set(0);
        clear(&self.body);
        self.body.append(&reading(self.context.lang));
        let (log, period) = (self.context.log.clone(), self.period.get());
        let page = self.clone();
        ask(
            move || load(&log, period.since()),
            move |answer| {
                if page.turn.is_current(turn) {
                    page.answer(answer);
                }
            },
        );
    }

    fn answer(self: &Rc<Self>, answer: Result<Loaded, Problem>) {
        let lang = self.context.lang;
        clear(&self.body);
        let loaded = match answer {
            Ok(loaded) => loaded,
            Err(cause) => {
                let page = self.clone();
                let problem = problem(lang, &cause.text(lang), move || page.load());
                return self.body.append(&problem);
            }
        };
        let names = [
            lang.pick("All", "Tudo"),
            lang.pick("Packages", "Pacotes"),
            lang.pick("Restarts", "Reinicializações"),
            lang.pick("Errors", "Erros"),
        ];
        let kinds = [Kind::All, Kind::Packages, Kind::Boots, Kind::Errors];
        let page = self.clone();
        let tabs = row(8);
        let buttons = choices(&names.map(str::to_owned), "pill", move |index| {
            page.kind.set(kinds[index]);
            page.page.set(0);
            page.render();
        });
        for (button, kind) in buttons.iter().zip(kinds) {
            // The choice stays when the period changes.
            button.set_active(kind == self.kind.get());
            tabs.append(button);
        }
        self.body.append(&tabs);
        let warned = errors::data_warnings(lang, &loaded.analysis, errors::explain);
        if !warned.is_empty() {
            self.body.append(&warnings(lang, &warned));
        }
        self.body.append(&self.results);
        self.body.append(&notice(
            "dialog-information-symbolic",
            lang.pick(
                "Source: the log of pacman and the journal",
                "Fonte: registro do pacman e journal",
            ),
            &[lang
                .pick(
                    "Verify only reads them. No package or service is changed.",
                    "O Verify apenas os lê. Nenhum pacote ou serviço é alterado.",
                )
                .to_owned()],
        ));
        self.loaded.replace(Some(Rc::new(loaded)));
        self.render();
    }

    /// What passes the filters, newest first.
    fn items<'a>(&self, loaded: &'a Loaded) -> Vec<Item<'a>> {
        let analysis = &loaded.analysis;
        let found = analysis.suspects.as_ref().ok();
        let new = analysis.errors.new.iter().enumerate();
        let new = new.map(|(i, group)| (group, found.and_then(|all| all.get(i))));
        let package = self.package.text();
        let filter = Filter {
            since: analysis.since,
            until: self.period.get().until.unwrap_or(i64::MAX),
            package: Some(package.trim()).filter(|name| !name.is_empty()),
        };
        let boots = &analysis.collected.boots;
        let mut items = timeline(&analysis.transactions, boots, new, &filter);
        items.retain(|item| match self.kind.get() {
            Kind::All => true,
            Kind::Packages => matches!(item.event, Event::Transaction(_)),
            Kind::Boots => matches!(item.event, Event::Boot { .. }),
            Kind::Errors => matches!(item.event, Event::Error(..)),
        });
        items.reverse();
        if self.period.get().choice == 0 {
            items.truncate(NEWEST);
        }
        items
    }

    fn render(self: &Rc<Self>) {
        let lang = self.context.lang;
        let Some(loaded) = self.loaded.borrow().clone() else {
            return;
        };
        clear(&self.results);
        let items = self.items(&loaded);
        if items.is_empty() {
            let words = lang.pick("Nothing here.", "Nada por aqui.");
            return self.results.append(&empty(words));
        }
        let first = self.page.get() * PAGE;
        let list = gtk::ListBox::new();
        list.add_css_class("choices");
        list.set_selection_mode(gtk::SelectionMode::Browse);
        for item in items.iter().skip(first).take(PAGE) {
            list.append(&item_row(lang, item));
        }
        let details = column(0);
        let (page, side) = (self.clone(), details.clone());
        list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let Some(loaded) = page.loaded.borrow().clone() else {
                return;
            };
            let index = first + usize::try_from(row.index()).unwrap_or(0);
            if let Some(item) = page.items(&loaded).get(index) {
                clear(&side);
                side.append(&item_details(lang, item));
            }
        });
        list.select_row(list.row_at_index(0).as_ref());

        let panel = panel();
        let names = row(8);
        pad(&names, 11);
        let name = caption(lang.pick("Date and kind", "Data e tipo"));
        name.set_hexpand(true);
        names.append(&name);
        names.append(&caption(lang.pick("Packages", "Pacotes")));
        panel.append(&names);
        panel.append(&list);
        panel.append(&line());
        let foot = column(6);
        pad(&foot, 11);
        let total = count(
            items.len(),
            lang.pick("event", "evento"),
            lang.pick("events", "eventos"),
        );
        foot.append(&text(&total, &["small", "muted"]));
        if items.len() > PAGE {
            let page = self.clone();
            foot.append(&pages(
                lang,
                self.page.get(),
                PAGE,
                items.len(),
                move |target| {
                    page.page.set(target);
                    page.render();
                },
            ));
        }
        panel.append(&foot);
        self.results.append(&side_by_side(&panel, &details, (5, 8)));
    }
}

fn item_row(lang: Lang, item: &Item) -> gtk::ListBoxRow {
    let content = row(11);
    let icon = gtk::Image::from_icon_name;
    match item.event {
        Event::Transaction(_) => content.append(&package(16)),
        Event::Boot { .. } => content.append(&icon("system-shutdown-symbolic")),
        Event::Error(..) => content.append(&icon("dialog-error-symbolic")),
    }
    let texts = column(3);
    texts.set_hexpand(true);
    texts.append(&short(&when(lang, item.time), &["body", "strong"]));
    texts.append(&short(&title(lang, item), &["small", "muted"]));
    content.append(&texts);
    let row = gtk::ListBoxRow::new();
    match item.event {
        Event::Transaction(transaction) => {
            content.append(&text(
                &transaction.changes.len().to_string(),
                &["body", "muted"],
            ));
        }
        Event::Error(..) => row.add_css_class("failed"),
        Event::Boot { .. } => {}
    }
    row.set_child(Some(&content));
    row
}

fn item_details(lang: Lang, item: &Item) -> gtk::Box {
    let title = title(lang, item);
    match &item.event {
        Event::Transaction(transaction) => {
            details::transaction(lang, item.time, &title, transaction)
        }
        Event::Boot { kernel, previous } => {
            details::boot(lang, item.time, &title, kernel, *previous)
        }
        Event::Error(group, found) => details::error(lang, group, true, *found),
    }
}

fn title(lang: Lang, item: &Item) -> String {
    match &item.event {
        Event::Transaction(transaction) => kind_name(lang, transaction.kind()).to_owned(),
        Event::Boot { previous, .. } => match previous {
            Some(_) => lang.pick("Started with another kernel", "Iniciou com outro kernel"),
            None => lang.pick("The computer started", "O computador iniciou"),
        }
        .to_owned(),
        Event::Error(group, _) => sentence(errors::text(lang, &group.key)),
    }
}

fn kind_name(lang: Lang, kind: kind::Kind) -> &'static str {
    match kind {
        kind::Kind::Upgrade => lang.pick("Package update", "Atualização de pacotes"),
        kind::Kind::Install => lang.pick("Package installation", "Instalação de pacotes"),
        kind::Kind::Remove => lang.pick("Package removal", "Remoção de pacotes"),
        kind::Kind::Downgrade => {
            lang.pick("Return to older versions", "Volta a versões anteriores")
        }
        kind::Kind::Reinstall => lang.pick("Package reinstallation", "Reinstalação de pacotes"),
        kind::Kind::Mixed => lang.pick("Package changes", "Mudanças de pacotes"),
    }
}
