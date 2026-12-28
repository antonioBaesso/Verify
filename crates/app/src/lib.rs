//! The window of Verify. It only shows what `core` and `collector` answer.

mod data_page;
mod details;
mod errors_page;
mod history_page;
mod period;
mod report_dialog;
mod shell;
mod source;
mod theme;
mod widgets;

pub use shell::open;
pub use theme::{DARK, LIGHT, Palette};

pub const ID: &str = "io.github.antoniobaesso.Verify";
pub const PACMAN_LOG: &str = "/var/log/pacman.log";
