#![cfg_attr(not(test), windows_subsystem = "windows")]

mod appearance;
mod dialog;
mod docking;
mod gateway;
mod i18n;
mod journal;
mod link;
mod paint;
mod placement;
mod probe;
mod quality;
mod retention;
mod startup;
mod taskbar;
mod ui;
mod win;

const VERSION_LABEL: &str = concat!("Codex Link ", env!("CARGO_PKG_VERSION"));

fn main() {
    ui::run();
}
