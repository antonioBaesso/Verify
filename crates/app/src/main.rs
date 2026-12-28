use std::path::PathBuf;

use gtk::glib::ExitCode;
use gtk::prelude::*;
use verify_app::{ID, PACMAN_LOG, open};
use verify_words::Lang;

fn main() -> ExitCode {
    let app = gtk::Application::builder().application_id(ID).build();
    app.connect_activate(|app| {
        // Opening it again shows the window that already exists.
        match app.active_window() {
            Some(window) => window.present(),
            None => open(app, Lang::from_env(), PathBuf::from(PACMAN_LOG)).present(),
        }
    });
    app.run()
}
