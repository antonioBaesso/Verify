//! Opens the real window on a virtual screen, with the same fake machine as the terminal tests.
//!
//! GTK needs its own process and environment, so each test runs this file again with `inside`.
//! `SHOTS=folder` also saves pictures of the pages.

#[path = "../../cli/tests/machine/mod.rs"]
mod machine;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk};
use machine::{Machine, days_ago, entry};
use verify_words::Lang;

struct Screen(Child);

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs a scenario of `inside` in the window of this machine.
fn run(machine: &Machine, scenario: &str, lang: &str) {
    let sockets = std::env::temp_dir().join(format!("verify-{}-{scenario}", std::process::id()));
    std::fs::create_dir_all(&sockets).unwrap();
    let screen = Command::new("gtk4-broadwayd")
        .arg("--unixsocket")
        .arg(sockets.join("http"))
        .arg(":5")
        .env("XDG_RUNTIME_DIR", &sockets)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the tests need gtk4-broadwayd, from the package gtk4");
    let screen = Screen(screen);
    let start = Instant::now();
    while !sockets.join("broadway6.socket").exists() {
        assert!(start.elapsed() < Duration::from_secs(10), "no screen");
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "inside", "--nocapture"])
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", machine.root.join("bin").display()),
        )
        .env("FAKE", &machine.root)
        .env("SCENARIO", scenario)
        .env("HOME", &machine.root)
        .env("XDG_STATE_HOME", machine.root.join("state"))
        .env("XDG_RUNTIME_DIR", &sockets)
        .env("XDG_CURRENT_DESKTOP", "KDE")
        .env("GDK_BACKEND", "broadway")
        .env("BROADWAY_DISPLAY", ":5")
        .env("GSK_RENDERER", "cairo")
        .env("GSETTINGS_BACKEND", "memory")
        .env("GTK_A11Y", "none")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nowhere")
        .env("LC_ALL", lang)
        .env("TZ", "UTC")
        .output()
        .unwrap();
    drop(screen);
    let _ = std::fs::remove_dir_all(&sockets);
    let text = String::from_utf8_lossy(&output.stderr);
    // Not about the window: the virtual screen does not know every key of the keyboard, and the
    // C library may not have the language of the test, which Verify does not need.
    let outside = ["Can't handle", "Locale not supported by C library"];
    let lines = text
        .lines()
        .filter(|line| !outside.iter().any(|known| line.contains(known)));
    let text: String = lines.map(|line| format!("{line}\n")).collect();
    assert!(output.status.success(), "{text}");
    for problem in ["Gtk-CRITICAL", "Gtk-WARNING", "Theme parsing"] {
        assert!(!text.contains(problem), "{text}");
    }
}

/// `a` was installed 5 days ago, the computer restarted a day later and `a` failed.
fn broken(name: &str) -> Machine {
    let machine = Machine::new(name);
    let day = machine::date(days_ago(5)).replace(' ', "T");
    let old = machine::date(days_ago(20)).replace(' ', "T");
    let mut log = format!("[{old}:00+0000] [ALPM] transaction started\n");
    for number in 0..130 {
        log += &format!("[{old}:00+0000] [ALPM] upgraded lib{number} (1-1 -> 2-1)\n");
    }
    log += &format!(
        "[{old}:00+0000] [ALPM] transaction completed\n\
         [{day}:00+0000] [ALPM] transaction started\n\
         [{day}:00+0000] [ALPM] installed a (1-1)\n\
         [{day}:00+0000] [ALPM] transaction completed\n"
    );
    machine.write("pacman.log", &log);
    machine.write(
        "boots",
        &format!(
            r#"[{{"boot_id":"a1","first_entry":{}000000}},{{"boot_id":"b2","first_entry":{}000000}}]"#,
            days_ago(30),
            days_ago(4)
        ),
    );
    machine.write("owners", "/usr/bin/a is owned by a 1-1\n");
    let fields = r#"{"_EXE":"/usr/bin/a","#;
    let mut entries = entry("1", days_ago(12), "old trouble");
    entries += &entry("2", days_ago(4) + 60, "boom `x` for zelda").replacen('{', fields, 1);
    machine.write("entries", &entries);
    machine
}

#[test]
fn shows_errors_suspects_and_the_report() {
    run(&broken("window-errors"), "errors", "C");
}

#[test]
fn shows_the_history_with_filters() {
    run(&broken("window-history"), "history", "C");
}

#[test]
fn deletes_the_data_only_after_a_yes() {
    run(&broken("window-data"), "data", "C");
}

#[test]
fn a_damaged_history_can_be_deleted() {
    let machine = broken("window-damaged");
    std::fs::create_dir_all(machine.database().parent().unwrap()).unwrap();
    std::fs::write(machine.database(), "z".repeat(8192)).unwrap();
    run(&machine, "damaged", "C");
    assert!(!machine.database().exists());
}

#[test]
fn a_deletion_that_failed_says_why() {
    let machine = broken("window-refused");
    // Something that is not a file is in its place.
    std::fs::create_dir_all(machine.database()).unwrap();
    run(&machine, "refused", "C");
}

#[test]
fn a_log_without_changes_asks_for_a_period() {
    let machine = broken("window-empty");
    machine.write("pacman.log", "");
    run(&machine, "empty", "C");
}

#[test]
fn speaks_portuguese_in_both_themes() {
    run(&broken("window-pt"), "portuguese", "pt_BR.UTF-8");
}

#[test]
fn remembers_the_theme() {
    let machine = broken("window-theme");
    let file = machine.database().with_file_name("theme");
    run(&machine, "choose-dark", "C");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "dark");
    run(&machine, "dark-again", "C");
    assert!(!file.exists());
    // Something else in the file is the same as no choice.
    std::fs::write(&file, "pink").unwrap();
    run(&machine, "follows-system", "C");
}

/// A computer that does not exist, for the pictures of the README: `scripts/make_gif.sh`.
#[test]
fn shows_the_example_of_the_readme() {
    for (name, lang) in [("en", "C"), ("pt", "pt_BR.UTF-8")] {
        let machine = Machine::new(&format!("window-readme-{name}"));
        let mut log = String::new();
        for (days, lines) in [
            (12, "upgraded bluez (5.80-1 -> 5.81-1)"),
            (6, "installed krita (5.3.1-1)"),
            (
                2,
                "upgraded qt6-base (6.9.1-1 -> 6.10.0-1)|upgraded plasma-workspace (6.4.5-1 -> 6.5.0-1)|upgraded firefox (145.0-1 -> 146.0-1)|installed kdiagram (3.0.1-2)",
            ),
        ] {
            let time = machine::date(days_ago(days)).replace(' ', "T");
            log += &format!("[{time}:00+0000] [ALPM] transaction started\n");
            for line in lines.split('|') {
                log += &format!("[{time}:00+0000] [ALPM] {line}\n");
            }
            log += &format!("[{time}:00+0000] [ALPM] transaction completed\n");
        }
        machine.write("pacman.log", &log);
        let started = days_ago(2) + 1200;
        let failed = started + 180;
        machine.write(
            "boots",
            &format!(
                r#"[{{"boot_id":"a1","first_entry":{}000000}},{{"boot_id":"b2","first_entry":{started}000000}}]"#,
                days_ago(12) + 900,
            ),
        );
        machine.write(
            "owners",
            "/usr/bin/plasmashell is owned by plasma-workspace 6.5.0-1\n",
        );
        machine.write(
            "installed",
            "Name : plasma-workspace\nProvides : None\nDepends On : qt6-base\n\n\
             Name : qt6-base\nProvides : None\nDepends On : None\n\n\
             Name : firefox\nProvides : None\nDepends On : None\n",
        );
        let error = |cursor: &str, time: i64, program: &str, message: &str| {
            entry(cursor, time, message)
                .replace("app.service", &format!("{program}.service"))
                .replace(
                    "\"app\"",
                    &format!("\"{program}\",\"_EXE\":\"/usr/bin/{program}\""),
                )
        };
        let shell = "error loading the panel: module org.kde.plasma.clock is not installed";
        let entries = [
            error(
                "1",
                days_ago(11),
                "bluetoothd",
                "Failed to set mode: Blocked through rfkill",
            ),
            error("2", failed, "plasmashell", shell),
            error(
                "3",
                started + 60,
                "bluetoothd",
                "Failed to set mode: Blocked through rfkill",
            ),
            error("4", days_ago(1), "plasmashell", shell),
        ];
        machine.write("entries", &entries.concat());
        run(&machine, "readme", lang);
    }
}

/// Never by itself: `run` prepares the environment.
#[test]
#[ignore = "started by the other tests"]
fn inside() {
    let Ok(scenario) = std::env::var("SCENARIO") else {
        return;
    };
    let window = Window::open();
    match scenario.as_str() {
        "errors" => errors(&window),
        "choose-dark" => {
            assert_eq!(window.theme(), "System");
            window.press("Dark");
            assert_eq!(window.theme(), "Dark");
        }
        "dark-again" => {
            assert_eq!(window.theme(), "Dark");
            window.press("System");
        }
        "follows-system" => assert_eq!(window.theme(), "System"),
        "history" => history(&window),
        "data" => data(&window),
        "damaged" => damaged(&window),
        "refused" => refused(&window),
        "empty" => empty(&window),
        "readme" => readme(&window),
        "portuguese" => portuguese(&window),
        other => panic!("{other}"),
    }
}

fn errors(window: &Window) {
    window.wait_for("New  1");
    window.wait_for("The program that failed belongs to this package");
    assert!(window.shows("high confidence"));
    assert!(!window.shows("Old trouble"));
    // Closing the calendar without choosing changes nothing.
    let list = window.find(|widget| widget.is::<gtk::DropDown>()).remove(0);
    let list = list.downcast::<gtk::DropDown>().unwrap();
    list.set_selected(4);
    window.wait_for("Apply");
    let popover = window.find(|widget| widget.is::<gtk::Popover>()).remove(0);
    popover.downcast::<gtk::Popover>().unwrap().popdown();
    window.wait_until("last change", || list.selected() == 0);
    assert!(window.shows("New  1"));
    list.set_selected(4);
    window.press("Apply");
    window.wait_for("New  0");
    assert!(window.shows("Since 20"));
    list.set_selected(0);
    window.wait_for("New  1");

    window.press("Recurring  1");
    window.wait_for("Old trouble");
    window.wait_for("It already existed before this period");
    assert!(!window.shows("Boom `x`"));

    window.press("Report");
    window.wait_for("## Verify report");
    let shown = window.report();
    // The name of the person never leaves, and the message cannot leave its fence.
    assert!(
        shown.contains("```text\napp.service (app)\nboom `x` for <user>\n```"),
        "{shown}"
    );
    window.press("Copy");
    window.wait_for("Report copied.");
    let copied = window.wait(window.root.clipboard().read_text_future());
    assert_eq!(copied.unwrap().unwrap(), shown);
}

fn history(window: &Window) {
    window.press("History");
    window.wait_for("6 events");
    let titles = [
        "Boom `x`",
        "The computer started",
        "Package installation",
        "Package update",
    ];
    let all = window.texts();
    let places = titles.map(|title| all.iter().position(|text| text.starts_with(title)).unwrap());
    assert!(places.is_sorted(), "{places:?}");

    window.press("Packages");
    window.wait_for("2 events");
    window.select(1);
    window.wait_for("Package update · 130 packages");
    assert!(window.shows("lib99") && !window.shows("lib100"));
    window.press("Show more (30)");
    window.wait_for("lib129");

    window.press("All");
    let entry = window
        .find(|widget| widget.is::<gtk::SearchEntry>())
        .remove(0);
    entry
        .downcast::<gtk::SearchEntry>()
        .unwrap()
        .set_text(" a ");
    window.wait_for("2 events");
    window.press("Restarts");
    window.wait_for("Nothing here.");
}

fn data(window: &Window) {
    window.wait_for("New  1");
    window.press("Local data");
    window.wait_for("state/verify/verify.sqlite");
    window.wait_for("disable --now verify-collect.timer");
    window.press("Dark");
    window.press("Delete history…");
    window.wait_for("Delete the history?");
    window.press("Cancel");
    window.wait_until("end of the dialog", || !window.shows("Delete the history?"));
    assert!(!window.shows("History deleted."));
    window.press("Delete history…");
    window.press("Delete history");
    window.wait_for("History deleted.");
    window.wait_for("never");
    let state = std::env::var("XDG_STATE_HOME").unwrap();
    assert!(!PathBuf::from(state).join("verify").exists());
    assert_eq!(window.theme(), "System");
    // The other pages must not keep what was deleted.
    window.press("Errors");
    window.wait_for("Reading the journal");
    window.wait_for("New  1");
}

fn damaged(window: &Window) {
    window.wait_for("Try again");
    window.press("Local data");
    window.wait_for("PLACE OF THE DATABASE");
    window.press("Delete history…");
    window.press("Delete history");
    window.wait_for("History deleted.");
}

fn refused(window: &Window) {
    window.press("Local data");
    window.wait_for("Try again");
    window.press("Delete history…");
    window.press("Delete history");
    let failed = || {
        window
            .texts()
            .into_iter()
            .filter(|text| text.starts_with("Could not use the history"))
    };
    window.wait_until("reason", || failed().count() == 2);
}

fn empty(window: &Window) {
    window.wait_for("The pacman log shows no change. Choose a period.");
    let list = window.find(|widget| widget.is::<gtk::DropDown>()).remove(0);
    list.downcast::<gtk::DropDown>().unwrap().set_selected(3);
    window.wait_for("Boom `x`");
}

fn portuguese(window: &Window) {
    window.wait_for("Novos  1");
    window.wait_for("O programa que falhou pertence a este pacote");
    for (theme, name) in [("Escuro", "dark"), ("Claro", "light")] {
        window.press(theme);
        window.press("Erros");
        window.shot(&format!("errors-{name}"));
        window.press("Histórico");
        window.wait_for("6 eventos");
        window.press("Pacotes");
        window.wait_for("2 eventos");
        window.shot(&format!("history-{name}"));
        window.press("Tudo");
        window.press("Dados locais");
        window.wait_for("LOCAL DO BANCO");
        window.shot(&format!("data-{name}"));
    }
    window.press("Erros");
    window.press("Relatório");
    window.wait_for("## Relatório do Verify");
    window.shot("report-light");
}

fn readme(window: &Window) {
    let lang = Lang::from_env();
    let name = |shot: &str| format!("{shot}-{}", lang.pick("en", "pt"));
    window.wait_for("plasma-workspace");
    window.wait_for("qt6-base");
    window.press(lang.pick("Dark", "Escuro"));
    window.shot(&name("1-errors"));
    window.press(lang.pick("Report", "Relatório"));
    window.wait_for(lang.pick("## Verify report", "## Relatório do Verify"));
    window.shot(&name("2-report"));
    let dialog = gtk::Window::list_toplevels().into_iter();
    let dialog = dialog.filter(|window| !window.is::<gtk::ApplicationWindow>());
    for dialog in dialog.filter_map(|window| window.downcast::<gtk::Window>().ok()) {
        dialog.close();
    }
    window.press(lang.pick("Light", "Claro"));
    window.shot(&name("3-errors"));
    window.press(lang.pick("Dark", "Escuro"));
    window.press(lang.pick("History", "Histórico"));
    window.press(lang.pick("Packages", "Pacotes"));
    window.wait_for(lang.pick("3 events", "3 eventos"));
    window.shot(&name("4-history"));
}

struct Window {
    root: gtk::ApplicationWindow,
    _app: gtk::Application,
}

impl Window {
    fn open() -> Self {
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(gio::Cancellable::NONE).unwrap();
        let lang = Lang::from_env();
        let log = PathBuf::from(std::env::var("FAKE").unwrap()).join("pacman.log");
        let root = verify_app::open(&app, lang, log);
        root.present();
        Self { root, _app: app }
    }

    fn wait_until(&self, what: &str, ready: impl Fn() -> bool) {
        let start = Instant::now();
        while !ready() {
            let late = start.elapsed() > Duration::from_secs(20);
            assert!(!late, "no {what} on the screen: {:#?}", self.texts());
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait<T>(&self, future: impl Future<Output = T>) -> T {
        glib::MainContext::default().block_on(future)
    }

    fn wait_for(&self, text: &str) {
        self.wait_until(text, || self.shows(text));
    }

    fn find(&self, wanted: impl Fn(&gtk::Widget) -> bool) -> Vec<gtk::Widget> {
        let windows = gtk::Window::list_toplevels();
        let mut left: Vec<_> = windows.into_iter().rev().collect();
        let mut found = Vec::new();
        while let Some(widget) = left.pop() {
            if !widget.is_mapped() {
                continue;
            }
            let mut child = widget.last_child();
            while let Some(next) = child {
                child = next.prev_sibling();
                left.push(next);
            }
            if wanted(&widget) {
                found.push(widget);
            }
        }
        found
    }

    /// Everything written on the screen, from top to bottom.
    fn texts(&self) -> Vec<String> {
        let labels = self.find(|widget| widget.is::<gtk::Label>()).into_iter();
        let labels = labels.map(|label| label.downcast::<gtk::Label>().unwrap().text().into());
        labels.chain([self.report()]).collect()
    }

    fn report(&self) -> String {
        let views = self.find(|widget| widget.is::<gtk::TextView>()).pop();
        views.map_or_else(String::new, |view| {
            let buffer = view.downcast::<gtk::TextView>().unwrap().buffer();
            let (start, end) = buffer.bounds();
            buffer.text(&start, &end, true).into()
        })
    }

    fn shows(&self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown.contains(text))
    }

    /// Presses the last button with this name: a dialog comes after the window.
    fn press(&self, name: &str) {
        let named = |widget: &gtk::Widget| {
            let mut left = vec![widget.clone()];
            while let Some(next) = left.pop() {
                if next
                    .downcast_ref::<gtk::Label>()
                    .is_some_and(|label| label.text() == name)
                {
                    return true;
                }
                left.extend(std::iter::successors(
                    next.first_child(),
                    gtk::Widget::next_sibling,
                ));
            }
            false
        };
        let find = || {
            self.find(|widget| widget.is::<gtk::Button>() && named(widget))
                .pop()
        };
        self.wait_until(name, || find().is_some_and(|button| button.is_sensitive()));
        find()
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
    }

    /// The button of the theme that is on.
    fn theme(&self) -> String {
        let on = |widget: &gtk::Widget| {
            let button = widget.downcast_ref::<gtk::ToggleButton>();
            button.is_some_and(|button| button.is_active() && button.has_css_class("pill"))
        };
        let wanted = ["System", "Light", "Dark"];
        let names = self.find(on).into_iter().filter_map(|button| {
            let label = button.downcast::<gtk::ToggleButton>().unwrap().label()?;
            wanted.contains(&label.as_str()).then(|| label.to_string())
        });
        let names: Vec<_> = names.collect();
        assert_eq!(names.len(), 1, "{names:?}");
        names.concat()
    }

    fn select(&self, index: i32) {
        let list = self.find(|widget| widget.is::<gtk::ListBox>()).remove(0);
        let list = list.downcast::<gtk::ListBox>().unwrap();
        list.select_row(list.row_at_index(index).as_ref());
    }

    fn shot(&self, name: &str) {
        let Ok(folder) = std::env::var("SHOTS") else {
            return;
        };
        let start = Instant::now();
        self.wait_until("time", || start.elapsed() > Duration::from_millis(400));
        let window = gtk::Window::list_toplevels();
        let mut windows = window.into_iter().filter(|window| window.is_mapped());
        let window = windows
            .find(|window| window.is::<gtk::Window>() && !window.is::<gtk::ApplicationWindow>());
        let window = window.unwrap_or_else(|| self.root.clone().upcast());
        // Nobody looks at the virtual screen, so it draws nothing by itself.
        let window = window.downcast::<gtk::Window>().unwrap();
        let child = window.child().unwrap();
        // The virtual screen is small, but the picture does not depend on it.
        let (width, height) = if window.is::<gtk::ApplicationWindow>() {
            (1120, 860)
        } else {
            window.default_size()
        };
        // The second time, the pages that scroll already know their size.
        for _ in 0..2 {
            for widget in self.find(|_| true) {
                widget.queue_resize();
            }
            child.measure(gtk::Orientation::Horizontal, -1);
            child.measure(gtk::Orientation::Vertical, width);
            child.allocate(width, height, -1, None);
        }
        let snapshot = gtk::Snapshot::new();
        window.snapshot_child(&child, &snapshot);
        let node = snapshot.to_node().unwrap();
        let renderer = gsk::CairoRenderer::new();
        renderer.realize(None::<&gdk::Surface>).unwrap();
        #[allow(clippy::cast_precision_loss)]
        let area = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
        let texture = renderer.render_texture(&node, Some(&area));
        texture.save_to_png(format!("{folder}/{name}.png")).unwrap();
        renderer.unrealize();
    }
}

/// GTK gives these names to the edges of what scrolls, so a style for them covers the page.
#[test]
fn the_style_does_not_paint_the_edges_of_gtk() {
    let style = include_str!("../src/style.css");
    for edge in [".top", ".bottom", ".left", ".right"] {
        assert!(!style.contains(edge), "{edge}");
    }
}

#[test]
fn both_themes_have_enough_contrast() {
    let light = |color: &str| {
        let part = |i: usize| f64::from(u8::from_str_radix(&color[i..i + 2], 16).unwrap()) / 255.0;
        let linear = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(part(1)) + 0.7152 * linear(part(3)) + 0.0722 * linear(part(5)) + 0.05
    };
    for palette in [verify_app::DARK, verify_app::LIGHT] {
        let color = |name| light(palette.colors.iter().find(|(n, _)| *n == name).unwrap().1);
        let mut pairs = vec![
            ("accent", "selected"),
            ("accent", "page"),
            ("accent", "panel"),
            ("accent", "raised"),
            ("on_button", "button"),
            ("muted", "warning_back"),
            ("warning", "warning_back"),
            ("danger", "danger_back"),
        ];
        for back in [
            "page", "side", "panel", "inset", "raised", "selected", "notice",
        ] {
            pairs.extend([("text", back), ("muted", back)]);
        }
        for (text, back) in pairs {
            let (a, b) = (color(text), color(back));
            assert!(a.max(b) / a.min(b) >= 4.5, "{text} on {back}");
        }
    }
}
