//! Errors: what is new since a change and what was already there.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use verify_core::errors::ErrorGroup;
use verify_core::suspects::Suspects;
use verify_words::{Lang, errors};

use crate::details::{error, packages, when};
use crate::period::{Period, picker};
use crate::report_dialog;
use crate::source::{Context, Loaded, Problem, Turn, ask, load};
use crate::widgets::{
    button, caption, choices, clear, column, count, empty, line, notice, package, pad, page, pages,
    panel, problem, reading, row, sentence, short, side_by_side, text, warnings,
};

const PAGE: usize = 8;
const EN: &[(&str, Option<i64>)] = &[
    ("Since the last change", None),
    ("Last 24 hours", Some(1)),
    ("Last 7 days", Some(7)),
    ("Last 30 days", Some(30)),
];
const PT: &[(&str, Option<i64>)] = &[
    ("Desde a última alteração", None),
    ("Últimas 24 horas", Some(1)),
    ("Últimos 7 dias", Some(7)),
    ("Últimos 30 dias", Some(30)),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Show {
    New,
    Known,
    All,
}

pub struct ErrorsPage {
    context: Context,
    period: Cell<Period>,
    show: Cell<Show>,
    page: Cell<usize>,
    turn: Turn,
    /// If it was asked to load since it was opened or cleared.
    started: Cell<bool>,
    loaded: RefCell<Option<Rc<Loaded>>>,
    report: gtk::Button,
    reference: gtk::Box,
    body: gtk::Box,
    results: gtk::Box,
}

/// An error, if it is new and its suspects.
type Row<'a> = (&'a ErrorGroup, bool, Option<&'a Suspects>);

pub fn build(context: Context) -> (gtk::ScrolledWindow, Rc<ErrorsPage>) {
    let lang = context.lang;
    let (root, actions, content) = page(
        lang.pick("Diagnosis", "Diagnóstico"),
        lang.pick("System errors", "Erros do sistema"),
        lang.pick(
            "See what appeared after an update and what was already there.",
            "Veja o que apareceu depois de uma atualização e o que já era recorrente.",
        ),
    );
    let report = button(
        Some("edit-copy-symbolic"),
        lang.pick("Report", "Relatório"),
        &[],
    );
    let refresh = button(
        Some("view-refresh-symbolic"),
        lang.pick("Refresh", "Atualizar"),
        &["primary"],
    );
    actions.append(&report);
    actions.append(&refresh);

    let this = Rc::new(ErrorsPage {
        context,
        period: Cell::new(Period::preset(0, None)),
        show: Cell::new(Show::New),
        page: Cell::new(0),
        turn: Turn::default(),
        started: Cell::new(false),
        loaded: RefCell::default(),
        report,
        reference: column(3),
        body: column(18),
        results: column(18),
    });
    content.append(&this.top());
    content.append(&this.body);

    let page = this.clone();
    refresh.connect_clicked(move |_| page.load());
    let page = this.clone();
    this.report.connect_clicked(move |button| {
        if let Some(loaded) = page.loaded.borrow().clone() {
            report_dialog::open(button, page.context.lang, loaded);
        }
    });
    let page = this.clone();
    root.connect_map(move |_| page.load_if_needed());
    (root, this)
}

impl ErrorsPage {
    /// The last change and the period. It stays while the rest is read again.
    fn top(self: &Rc<Self>) -> gtk::Box {
        let (panel, content) = (panel(), row(13));
        pad(&content, 13);
        let icon = package(20);
        icon.add_css_class("accent");
        content.append(&icon);
        self.reference.set_hexpand(true);
        self.reference.set_valign(gtk::Align::Center);
        content.append(&self.reference);
        let page = self.clone();
        let presets = self.context.lang.pick(EN, PT);
        content.append(&picker(self.context.lang, presets, false, move |period| {
            page.period.set(period);
            page.load();
        }));
        panel.append(&content);
        panel
    }

    /// After the history was deleted. The page reads it again when it is shown.
    pub fn forget(&self) {
        self.turn.start();
        self.loaded.replace(None);
        self.started.set(false);
        clear(&self.body);
        clear(&self.results);
        clear(&self.reference);
        self.report.set_sensitive(false);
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
        self.report.set_sensitive(false);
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
        clear(&self.reference);
        let loaded = match answer {
            Ok(loaded) => Rc::new(loaded),
            Err(cause) => {
                let page = self.clone();
                let problem = problem(lang, &cause.text(lang), move || page.load());
                return self.body.append(&problem);
            }
        };
        self.show_reference(&loaded);
        let analysis = &loaded.analysis;
        let warned = errors::warnings(lang, analysis);
        if !warned.is_empty() {
            self.body.append(&warnings(lang, &warned));
        }
        let new = analysis.errors.new.len() + usize::try_from(analysis.errors.omitted).unwrap_or(0);
        let known = analysis.errors.known.len();
        let names = [
            format!("{}  {new}", lang.pick("New", "Novos")),
            format!("{}  {known}", lang.pick("Recurring", "Recorrentes")),
            format!("{}  {}", lang.pick("All", "Todos"), new + known),
        ];
        let page = self.clone();
        self.show.set(Show::New);
        let tabs = row(8);
        for tab in choices(&names, "pill", move |index| {
            page.show.set([Show::New, Show::Known, Show::All][index]);
            page.page.set(0);
            page.render();
        }) {
            tabs.append(&tab);
        }
        self.body.append(&tabs);
        self.body.append(&self.results);
        self.body.append(&notice(
            "dialog-information-symbolic",
            lang.pick("A suspect is not guilty", "Suspeito não é culpado"),
            &[lang
                .pick(
                    "A suspect has a link to what failed, but that does not prove the cause.",
                    "Um suspeito tem ligação com o que falhou, mas isso não prova a causa.",
                )
                .to_owned()],
        ));
        self.loaded.replace(Some(loaded));
        self.report.set_sensitive(true);
        self.render();
    }

    fn show_reference(&self, loaded: &Loaded) {
        let lang = self.context.lang;
        let since = when(lang, loaded.analysis.since);
        let since = format!(
            "{} {since}.",
            lang.pick("Comparing since", "Comparando desde")
        );
        let Some((time, number)) = loaded.last_change else {
            return self.reference.append(&text(&since, &["body", "strong"]));
        };
        let title = lang.pick("Last change", "Última alteração");
        let title = format!("{title} · {}", when(lang, time));
        self.reference.append(&text(&title, &["body", "strong"]));
        let info = format!("{}. {since}", packages(lang, number));
        self.reference.append(&text(&info, &["body", "muted"]));
    }

    fn render(self: &Rc<Self>) {
        let lang = self.context.lang;
        let Some(loaded) = self.loaded.borrow().clone() else {
            return;
        };
        clear(&self.results);
        let rows = rows(&loaded, self.show.get());
        if rows.is_empty() {
            let words = match self.show.get() {
                Show::New => lang.pick(
                    "No new error in this period.",
                    "Nenhum erro novo neste período.",
                ),
                _ => lang.pick("No error here.", "Nenhum erro aqui."),
            };
            return self.results.append(&empty(words));
        }
        let first = self.page.get() * PAGE;
        let list = gtk::ListBox::new();
        list.add_css_class("choices");
        list.set_selection_mode(gtk::SelectionMode::Browse);
        for (group, ..) in rows.iter().skip(first).take(PAGE) {
            list.append(&error_row(lang, group));
        }
        let details = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let (page, side) = (self.clone(), details.clone());
        list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let Some(loaded) = page.loaded.borrow().clone() else {
                return;
            };
            let index = first + usize::try_from(row.index()).unwrap_or(0);
            if let Some((group, is_new, found)) = self::rows(&loaded, page.show.get()).get(index) {
                clear(&side);
                side.append(&error(lang, group, *is_new, *found));
            }
        });
        list.select_row(list.row_at_index(0).as_ref());

        let panel = panel();
        let names = row(8);
        pad(&names, 11);
        let name = caption(lang.pick("Error / origin", "Erro / origem"));
        name.set_hexpand(true);
        names.append(&name);
        names.append(&caption(lang.pick("First seen", "1ª ocorrência")));
        panel.append(&names);
        panel.append(&list);
        panel.append(&line());
        let foot = column(6);
        pad(&foot, 11);
        let total: u64 = rows.iter().map(|(group, ..)| group.count).sum();
        let different = count(
            rows.len(),
            lang.pick("different error", "erro distinto"),
            lang.pick("different errors", "erros distintos"),
        );
        let total = occurrences(lang, total);
        foot.append(&text(
            &format!("{different} · {total}"),
            &["small", "muted"],
        ));
        if rows.len() > PAGE {
            let page = self.clone();
            foot.append(&pages(
                lang,
                self.page.get(),
                PAGE,
                rows.len(),
                move |target| {
                    page.page.set(target);
                    page.render();
                },
            ));
        }
        panel.append(&foot);
        self.results
            .append(&side_by_side(&panel, &details, (13, 9)));
    }
}

fn rows(loaded: &Loaded, show: Show) -> Vec<Row<'_>> {
    let analysis = &loaded.analysis;
    let found = analysis.suspects.as_ref().ok();
    let new = analysis.errors.new.iter().enumerate();
    let new = new.map(|(i, group)| (group, true, found.and_then(|all| all.get(i))));
    let known = analysis
        .errors
        .known
        .iter()
        .map(|group| (group, false, None));
    match show {
        Show::New => new.collect(),
        Show::Known => known.collect(),
        Show::All => new.chain(known).collect(),
    }
}

fn occurrences(lang: Lang, number: u64) -> String {
    count(
        usize::try_from(number).unwrap_or(usize::MAX),
        lang.pick("occurrence", "ocorrência"),
        lang.pick("occurrences", "ocorrências"),
    )
}

fn error_row(lang: Lang, group: &ErrorGroup) -> gtk::Box {
    let line = row(12);
    let texts = column(3);
    texts.set_hexpand(true);
    let message = sentence(errors::text(lang, &group.key));
    texts.append(&short(&message, &["body", "strong"]));
    let origin = errors::origin(&group.key);
    let origin = format!("{origin} · {}", occurrences(lang, group.count));
    texts.append(&short(&origin, &["small", "muted"]));
    line.append(&texts);
    let time = short(&when(lang, group.first_seen), &["mono", "muted"]);
    time.set_ellipsize(gtk::pango::EllipsizeMode::None);
    line.append(&time);
    line
}
