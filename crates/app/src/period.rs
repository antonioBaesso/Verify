//! Choosing since when, from a list or from a calendar.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use verify_words::Lang;

use crate::source::now;
use crate::widgets::{button, caption, column, row};

const DAY: i64 = 24 * 60 * 60;

#[derive(Clone, Copy)]
enum Start {
    LastChange,
    /// Counted again at each reading: the window may stay open for days.
    DaysAgo(i64),
    At(i64),
}

#[derive(Clone, Copy)]
pub struct Period {
    /// The position in the list. The last one is the calendar.
    pub choice: usize,
    start: Start,
    /// In seconds since 1970. Without it, it goes until now.
    pub until: Option<i64>,
}

impl Period {
    pub fn preset(choice: usize, days: Option<i64>) -> Self {
        Self {
            choice,
            start: days.map_or(Start::LastChange, Start::DaysAgo),
            until: None,
        }
    }

    /// In seconds since 1970, or nothing for the last change.
    pub fn since(self) -> Option<i64> {
        match self.start {
            Start::LastChange => None,
            Start::DaysAgo(days) => Some(now() - days * DAY),
            Start::At(time) => Some(time),
        }
    }
}

/// `presets` are names and how many days they go back. With `range`, the calendar asks for two days.
pub fn picker(
    lang: Lang,
    presets: &'static [(&'static str, Option<i64>)],
    range: bool,
    on_change: impl Fn(Period) + 'static,
) -> gtk::Box {
    let on_change = Rc::new(on_change);
    let custom = match range {
        true => lang.pick("Choose dates…", "Escolher datas…"),
        false => lang.pick("Choose a day…", "Escolher um dia…"),
    };
    let mut names: Vec<_> = presets.iter().map(|(name, _)| *name).collect();
    names.push(custom);
    let list = gtk::DropDown::from_strings(&names);
    list.set_valign(gtk::Align::Center);
    let label = lang.pick("Period", "Período");
    list.update_property(&[gtk::accessible::Property::Label(label)]);

    // The choice behind what the page shows, while the calendar is still open.
    let applied = Rc::new(Cell::new(list.selected()));
    let last = list.model().map_or(0, |names| names.n_items() - 1);
    let dates = gtk::MenuButton::builder()
        .label(custom)
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    let chosen = {
        let (dates, on_change, applied) = (dates.clone(), on_change.clone(), applied.clone());
        move |first: glib::DateTime, end: glib::DateTime| {
            // The calendar may give them in any order.
            let (first, end) = if first <= end {
                (first, end)
            } else {
                (end, first)
            };
            let show = |day: &glib::DateTime| day.format(lang.pick("%Y-%m-%d", "%d/%m/%Y"));
            let (Ok(start), Ok(shown_end)) = (show(&first), show(&end)) else {
                return;
            };
            dates.set_label(&match range {
                true => format!("{start} – {shown_end}"),
                false => format!("{} {start}", lang.pick("Since", "Desde")),
            });
            // The last day goes until its end, which is not always 24 hours later.
            let next = end.add_days(1).ok().as_ref().and_then(midnight);
            applied.set(last);
            on_change(Period {
                choice: presets.len(),
                start: Start::At(first.to_unix()),
                until: next.map(|next| next.to_unix() - 1).filter(|_| range),
            });
        }
    };
    let popover = calendar(lang, range, chosen);
    // Closed without choosing: goes back to the period on the page.
    let (back, before) = (list.downgrade(), applied.clone());
    popover.connect_closed(move |_| {
        if let Some(list) = back.upgrade() {
            list.set_selected(before.get());
        }
    });
    dates.set_popover(Some(&popover));

    let button = dates.clone();
    list.connect_selected_notify(move |list| {
        let choice = list.selected() as usize;
        let preset = presets.get(choice);
        button.set_visible(preset.is_none());
        if list.selected() == applied.get() {
            return;
        }
        match preset {
            Some((_, days)) => {
                applied.set(list.selected());
                on_change(Period::preset(choice, *days));
            }
            None => {
                // The list is still closing.
                let button = button.clone();
                glib::idle_add_local_once(move || button.popup());
            }
        }
    });
    let both = row(8);
    both.append(&list);
    both.append(&dates);
    both
}

fn calendar(
    lang: Lang,
    range: bool,
    on_choose: impl Fn(glib::DateTime, glib::DateTime) + 'static,
) -> gtk::Popover {
    let names: &[_] = match range {
        true => &[lang.pick("From", "De"), lang.pick("To", "Até")],
        false => &[lang.pick("Since", "Desde")],
    };
    let calendars = row(12);
    let days: Vec<_> = names
        .iter()
        .map(|name| {
            let side = column(6);
            let calendar = gtk::Calendar::new();
            side.append(&caption(name));
            side.append(&calendar);
            calendars.append(&side);
            calendar
        })
        .collect();
    let apply = button(None, lang.pick("Apply", "Aplicar"), &["primary"]);
    apply.set_halign(gtk::Align::End);
    let content = column(10);
    content.append(&calendars);
    content.append(&apply);
    let popover = gtk::Popover::builder().child(&content).build();
    let weak = popover.downgrade();
    apply.connect_clicked(move |_| {
        let midnight = |calendar: &gtk::Calendar| midnight(&calendar.date());
        let first = days.first().and_then(midnight);
        let last = days.last().and_then(midnight);
        if let (Some(first), Some(last)) = (first, last) {
            on_choose(first, last);
        }
        if let Some(popover) = weak.upgrade() {
            popover.popdown();
        }
    });
    popover
}

/// The start of the day here. Where clocks change at midnight, it is the first hour that exists.
fn midnight(day: &glib::DateTime) -> Option<glib::DateTime> {
    glib::DateTime::from_local(day.year(), day.month(), day.day_of_month(), 0, 0, 0.0).ok()
}
