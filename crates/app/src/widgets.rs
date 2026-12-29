//! Small pieces the pages share.

use gtk::prelude::*;
use gtk::{Align, Orientation, pango};
use verify_words::Lang;

pub fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(Orientation::Vertical, spacing)
}

pub fn row(spacing: i32) -> gtk::Box {
    gtk::Box::new(Orientation::Horizontal, spacing)
}

pub fn line() -> gtk::Separator {
    gtk::Separator::new(Orientation::Horizontal)
}

/// `classes` are names from `style.css`.
pub fn text(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(classes.to_vec())
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .natural_wrap_mode(gtk::NaturalWrapMode::None)
        .build()
}

/// In one line, cut at the end if there is no space.
pub fn short(content: &str, classes: &[&str]) -> gtk::Label {
    let label = text(content, classes);
    label.set_wrap(false);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label
}

/// Text the person may want to copy.
pub fn value(content: &str, classes: &[&str]) -> gtk::Label {
    let label = text(content, classes);
    label.set_selectable(true);
    label
}

pub fn caption(content: &str) -> gtk::Label {
    let label = text(&content.to_uppercase(), &["caption"]);
    label.set_wrap(false);
    label
}

pub fn tag(content: &str, kind: &str) -> gtk::Label {
    let label = text(content, &["tag", kind]);
    label.set_wrap(false);
    label.set_valign(Align::Center);
    label.set_halign(Align::Start);
    label
}

pub fn panel() -> gtk::Box {
    let panel = column(0);
    panel.add_css_class("panel");
    panel.set_overflow(gtk::Overflow::Hidden);
    panel.set_valign(Align::Start);
    panel
}

pub fn pad(widget: &impl IsA<gtk::Widget>, size: i32) {
    widget.set_margin_top(size);
    widget.set_margin_bottom(size);
    widget.set_margin_start(size);
    widget.set_margin_end(size);
}

/// A name on the left and its value on the right.
pub fn field(name: &str, content: &str) -> gtk::Box {
    let field = row(16);
    let name = text(name, &["body", "muted"]);
    name.set_valign(Align::Start);
    let content = value(content, &["body"]);
    content.set_hexpand(true);
    content.set_halign(Align::End);
    content.set_xalign(1.0);
    field.append(&name);
    field.append(&content);
    field
}

pub fn inset(name: &str) -> gtk::Box {
    let inset = column(5);
    inset.add_css_class("inset");
    inset.append(&caption(name));
    inset
}

pub fn notice(icon: &str, title: &str, lines: &[String]) -> gtk::Box {
    let notice = row(12);
    notice.add_css_class("notice");
    let image = gtk::Image::from_icon_name(icon);
    image.set_valign(Align::Start);
    let texts = column(4);
    texts.set_hexpand(true);
    texts.append(&text(title, &["body", "strong"]));
    for line in lines {
        texts.append(&text(line, &["body", "muted"]));
    }
    notice.append(&image);
    notice.append(&texts);
    notice
}

pub fn warnings(lang: Lang, lines: &[String]) -> gtk::Box {
    let title = lang.pick("About these results", "Sobre estes resultados");
    let notice = notice("dialog-warning-symbolic", title, lines);
    notice.add_css_class("warning");
    notice
}

pub fn button(icon: Option<&str>, name: &str, classes: &[&str]) -> gtk::Button {
    let content = row(8);
    content.set_halign(Align::Center);
    if let Some(icon) = icon {
        content.append(&gtk::Image::from_icon_name(icon));
    }
    content.append(&gtk::Label::new(Some(name)));
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(classes.to_vec())
        .valign(Align::Center)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// Buttons of which only one is on, starting with the first. `on_choose` receives its position.
pub fn choices(
    names: &[String],
    class: &str,
    on_choose: impl Fn(usize) + Clone + 'static,
) -> Vec<gtk::ToggleButton> {
    let mut buttons: Vec<gtk::ToggleButton> = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let button = gtk::ToggleButton::with_label(name);
        button.add_css_class(class);
        button.set_group(buttons.first());
        button.set_active(index == 0);
        let on_choose = on_choose.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                on_choose(index);
            }
        });
        buttons.push(button);
    }
    buttons
}

/// The list on the left and the details on the right, with `parts` of the width for each.
pub fn side_by_side(
    list: &impl IsA<gtk::Widget>,
    details: &impl IsA<gtk::Widget>,
    parts: (i32, i32),
) -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .column_spacing(16)
        .build();
    grid.attach(list, 0, 0, parts.0, 1);
    grid.attach(details, parts.0, 0, parts.1, 1);
    grid
}

pub fn clear(parent: &gtk::Box) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
}

/// A page with its title. The boxes are for the buttons at the top and for the content.
pub fn page(section: &str, title: &str, intro: &str) -> (gtk::ScrolledWindow, gtk::Box, gtk::Box) {
    let content = column(18);
    content.set_margin_top(28);
    content.set_margin_bottom(28);
    content.set_margin_start(32);
    content.set_margin_end(32);
    content.append(&text(&section.to_uppercase(), &["section"]));
    let top = row(16);
    let texts = column(8);
    texts.set_hexpand(true);
    let title = text(title, &["title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    texts.append(&title);
    texts.append(&text(intro, &["muted"]));
    let actions = row(8);
    actions.set_valign(Align::Start);
    top.append(&texts);
    top.append(&actions);
    content.append(&top);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&content)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["page"])
        .build();
    (scroll, actions, content)
}

pub fn reading(lang: Lang) -> gtk::Box {
    let reading = row(12);
    reading.set_halign(Align::Center);
    reading.set_margin_top(48);
    let spinner = gtk::Spinner::new();
    spinner.start();
    reading.append(&spinner);
    let label = lang.pick("Reading the journal…", "Lendo o journal…");
    reading.append(&text(label, &["muted"]));
    reading
}

pub fn empty(content: &str) -> gtk::Box {
    let panel = panel();
    let label = text(content, &[]);
    label.set_halign(Align::Center);
    pad(&label, 32);
    panel.append(&label);
    panel
}

pub fn problem(lang: Lang, content: &str, retry: impl Fn() + 'static) -> gtk::Box {
    let problem = warnings(lang, &[sentence(content)]);
    let button = button(None, lang.pick("Try again", "Tentar de novo"), &["primary"]);
    button.connect_clicked(move |_| retry());
    problem.append(&button);
    problem
}

/// `1–8 of 20`, with buttons to change the page.
pub fn pages(
    lang: Lang,
    page: usize,
    size: usize,
    total: usize,
    go: impl Fn(usize) + Clone + 'static,
) -> gtk::Box {
    let first = page * size;
    let last = (first + size).min(total);
    let of = lang.pick("of", "de");
    let bar = row(8);
    let label = short(
        &format!("{}–{last} {of} {total}", first + 1),
        &["small", "muted"],
    );
    label.set_hexpand(true);
    bar.append(&label);
    for (icon, name, target) in [
        (
            "go-previous-symbolic",
            lang.pick("Previous page", "Página anterior"),
            page.checked_sub(1),
        ),
        (
            "go-next-symbolic",
            lang.pick("Next page", "Próxima página"),
            (last < total).then_some(page + 1),
        ),
    ] {
        let button = gtk::Button::from_icon_name(icon);
        button.set_tooltip_text(Some(name));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        button.set_sensitive(target.is_some());
        let go = go.clone();
        button.connect_clicked(move |_| {
            if let Some(target) = target {
                go(target);
            }
        });
        bar.append(&button);
    }
    bar
}

/// With a capital letter at the start.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// `1 error` or `2 errors`.
pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

/// Lines from point to point, in parts of the size.
type Drawing = &'static [&'static [(f64, f64)]];

const PULSE: Drawing = &[&[
    (0.06, 0.5),
    (0.26, 0.5),
    (0.4, 0.14),
    (0.62, 0.86),
    (0.76, 0.5),
    (0.94, 0.5),
]];
const PACKAGE: Drawing = &[
    &[
        (0.5, 0.07),
        (0.9, 0.28),
        (0.9, 0.72),
        (0.5, 0.93),
        (0.1, 0.72),
        (0.1, 0.28),
        (0.5, 0.07),
    ],
    &[(0.1, 0.28), (0.5, 0.5), (0.9, 0.28)],
    &[(0.5, 0.5), (0.5, 0.93)],
];

/// The heartbeat of the logo.
pub fn pulse(size: i32) -> gtk::DrawingArea {
    drawing(size, PULSE)
}

/// A box. The icon themes draw this one in very different ways.
pub fn package(size: i32) -> gtk::DrawingArea {
    drawing(size, PACKAGE)
}

fn drawing(size: i32, lines: Drawing) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(size)
        .content_height(size)
        .valign(Align::Center)
        .halign(Align::Center)
        .build();
    area.set_draw_func(move |area, context, width, height| {
        let (color, width, height) = (area.color(), f64::from(width), f64::from(height));
        let (red, green, blue) = (color.red(), color.green(), color.blue());
        context.set_source_rgba(red.into(), green.into(), blue.into(), color.alpha().into());
        context.set_line_width(width / 11.0);
        context.set_line_join(gtk::cairo::LineJoin::Round);
        context.set_line_cap(gtk::cairo::LineCap::Round);
        for line in lines {
            context.new_sub_path();
            for (x, y) in *line {
                context.line_to(x * width, y * height);
            }
        }
        // It can only fail if there is no memory, and then the drawing is the least of it.
        let _ = context.stroke();
    });
    area
}
