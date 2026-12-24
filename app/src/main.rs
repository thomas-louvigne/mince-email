//! Mince Email: a window, or with `-nw` a terminal interface.
// No console beside the window on Windows
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod dates;
mod notify;
mod reveal;
mod tui;
mod window;
mod writing;

use mince_backend::{config::Paths, secrets::Keyring, server::Network, Engine};
use std::process::ExitCode;

const USAGE: &str = "Mince Email: a mail client writing in org-mode or Markdown.

Usage: mince-email [-nw]

  -nw, -t, --tui   in the terminal, not in a window
  -V, --version    the version
  -h, --help       this help";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => println!("{USAGE}"),
        Some("-V" | "--version") => println!("mince-email {}", env!("CARGO_PKG_VERSION")),
        None | Some("-nw" | "-t" | "--tui") => if let Err(e) = start(args.is_empty()) { eprintln!("{e}"); return ExitCode::FAILURE; },
        Some(other) => { eprintln!("mince-email: {other}?\n\n{USAGE}"); return ExitCode::FAILURE; }
    }
    ExitCode::SUCCESS
}

fn start(window: bool) -> Result<(), Box<dyn std::error::Error>> {
    let paths = Paths::of_system().ok_or("no home folder")?;
    let (tx, events) = std::sync::mpsc::channel();
    let engine = Engine::new(paths, Box::new(Keyring), Box::new(Network), tx)?;
    for a in engine.accounts() { engine.watch(&a.name); }
    engine.watch_contacts();
    if window { window::run(engine, events)?; } else { tui::run(engine, events)?; }
    Ok(())
}
