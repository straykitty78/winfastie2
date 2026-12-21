#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// This is the composition root: it declares the code groups and starts the GUI.
// The custom paths are needed because `config`, `core`, and `modules` are siblings
// of `src`, not subdirectories inside it.
#[path = "../core/mod.rs"]
mod app_core;
#[path = "../config/mod.rs"]
mod config;
#[path = "../modules/mod.rs"]
mod modules;

fn main() -> eframe::Result<()> {
    // Propagate startup errors instead of hiding them behind a partially started application.
    modules::gui::run()
}
