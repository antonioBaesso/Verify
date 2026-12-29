//! Colors of the design and the choice between light and dark.

use std::cell::Cell;
use std::io;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use verify_collector::{default_path, save_theme, saved_theme};

pub struct Palette {
    pub colors: [(&'static str, &'static str); 19],
}

/// Sampled from the design.
pub const DARK: Palette = Palette {
    colors: [
        ("page", "#171b21"),
        ("side", "#20262e"),
        ("panel", "#20262e"),
        ("inset", "#191f27"),
        ("raised", "#252d37"),
        ("border", "#37424e"),
        ("text", "#f1f4f7"),
        ("muted", "#a3aeba"),
        ("accent", "#64c9f5"),
        ("button", "#64c9f5"),
        ("on_button", "#10202b"),
        ("selected", "#233e50"),
        ("selected_border", "#356682"),
        ("notice", "#23313c"),
        ("warning", "#ffb877"),
        ("warning_back", "#412f22"),
        ("danger", "#ffadad"),
        ("danger_back", "#3b292d"),
        ("danger_border", "#683f46"),
    ],
};

/// The same roles in a light version.
pub const LIGHT: Palette = Palette {
    colors: [
        ("page", "#f4f6f9"),
        ("side", "#e9eef3"),
        ("panel", "#ffffff"),
        ("inset", "#f1f4f8"),
        ("raised", "#e6ecf2"),
        ("border", "#cfd8e1"),
        ("text", "#19212a"),
        ("muted", "#51606e"),
        ("accent", "#086491"),
        ("button", "#086491"),
        ("on_button", "#ffffff"),
        ("selected", "#d9ecf7"),
        ("selected_border", "#8cc3e0"),
        ("notice", "#e6f2f9"),
        ("warning", "#8a4305"),
        ("warning_back", "#fce9d7"),
        ("danger", "#a1262d"),
        ("danger_back", "#fceaea"),
        ("danger_border", "#e5b4b6"),
    ],
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    System,
    Light,
    Dark,
}

impl Mode {
    /// How it is saved. Following the system is the same as no choice.
    fn name(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::Light => Some("light"),
            Self::Dark => Some("dark"),
        }
    }

    fn saved() -> Self {
        let name = default_path().and_then(|path| saved_theme(&path));
        let mut modes = [Self::Light, Self::Dark].into_iter();
        let known = modes.find(|mode| mode.name() == name.as_deref());
        known.unwrap_or(Self::System)
    }
}

#[derive(Clone)]
pub struct Theme {
    provider: gtk::CssProvider,
    mode: Rc<Cell<Mode>>,
    system_is_dark: Rc<Cell<bool>>,
}

impl Theme {
    pub fn install() -> Self {
        let theme = Self {
            provider: gtk::CssProvider::new(),
            mode: Rc::new(Cell::new(Mode::saved())),
            system_is_dark: Rc::new(Cell::new(false)),
        };
        if let Some(settings) = gtk::Settings::default() {
            let dark = settings.is_gtk_application_prefer_dark_theme();
            theme.system_is_dark.set(dark);
            // The design has its own look, so the theme of the desktop must not mix with it.
            settings.set_gtk_theme_name(Some("Default"));
        }
        if let Some(display) = gdk::Display::default() {
            let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
            gtk::style_context_add_provider_for_display(&display, &theme.provider, priority);
        }
        theme.apply();
        theme.follow_system();
        theme
    }

    pub fn mode(&self) -> Mode {
        self.mode.get()
    }

    /// Shows it and saves it. An error only means that it was not saved.
    pub fn choose(&self, mode: Mode) -> io::Result<()> {
        self.mode.set(mode);
        self.apply();
        default_path().map_or(Ok(()), |path| save_theme(&path, mode.name()))
    }

    /// The choice was deleted with everything else.
    pub fn forget(&self) {
        self.mode.set(Mode::System);
        self.apply();
    }

    fn apply(&self) {
        let dark = match self.mode.get() {
            Mode::System => self.system_is_dark.get(),
            Mode::Light => false,
            Mode::Dark => true,
        };
        let palette = if dark { &DARK } else { &LIGHT };
        let colors = palette.colors.iter();
        let colors: String = colors
            .map(|(name, color)| format!("@define-color v_{name} {color};\n"))
            .collect();
        let css = colors + include_str!("style.css");
        self.provider.load_from_string(&css);
        if let Some(settings) = gtk::Settings::default() {
            // Since GTK 4.20 this one replaces the other.
            let new = "gtk-interface-color-scheme";
            let kind = settings.find_property(new).map(|new| new.value_type());
            let class = kind.and_then(glib::EnumClass::with_type);
            let name = if dark { "dark" } else { "light" };
            if let Some(value) = class.and_then(|class| class.to_value_by_nick(name)) {
                settings.set_property_from_value(new, &value);
            } else {
                settings.set_gtk_application_prefer_dark_theme(dark);
            }
        }
    }

    /// GNOME, KDE and others tell through the portal if the person prefers dark.
    fn follow_system(&self) {
        let theme = self.clone();
        glib::spawn_future_local(async move {
            let portal = gio::DBusProxy::for_bus_future(
                gio::BusType::Session,
                gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES,
                None,
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Settings",
            );
            // Without a portal, the light one stays unless GTK was told otherwise.
            let Ok(portal) = portal.await else { return };
            let changed = theme.clone();
            portal.connect_local("g-signal", false, move |values| {
                let name: String = values.get(2)?.get().ok()?;
                let value: glib::Variant = values.get(3)?.get().ok()?;
                let is_scheme = value.n_children() == 3
                    && value.child_value(0).str() == Some(SPACE)
                    && value.child_value(1).str() == Some(KEY);
                if name == "SettingChanged" && is_scheme {
                    changed.system_says(&value.child_value(2));
                }
                None
            });
            let question = (SPACE, KEY).to_variant();
            let flags = gio::DBusCallFlags::NONE;
            let answer = portal.call_future("Read", Some(&question), flags, 2_000);
            if let Ok(answer) = answer.await
                && let Some(value) = answer.try_child_value(0)
            {
                theme.system_says(&value);
            }
            // It must live as long as the program to keep hearing about changes.
            std::future::pending::<()>().await;
            drop(portal);
        });
    }

    fn system_says(&self, value: &glib::Variant) {
        let mut value = value.clone();
        while let Some(inner) = value.as_variant() {
            value = inner;
        }
        if let Some(scheme) = value.get::<u32>() {
            self.system_is_dark.set(scheme == 1);
            self.apply();
        }
    }
}

const SPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";
