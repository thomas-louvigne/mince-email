//! The terminal interface: the same mails, actions, shortcuts and frames as the
//! window.

use crossterm::event::{self, Event as Input, KeyEventKind};
use mince_backend::{Engine, Event};
use std::sync::{mpsc::Receiver, Arc};
use std::time::{Duration, Instant};

mod actions;
mod acts;
mod attachments;
mod compose;
mod contacts;
mod drag;
mod folders;
mod highlight;
mod input;
mod keys;
mod names;
mod rules;
mod search;
mod signatures;
mod pictures;
mod popup;
mod reading;
mod settings;
mod state;
mod tabs;
mod terminal;
mod view;

use state::App;

/// How long the keyboard is waited for before looking at what the background says.
const TICK: Duration = Duration::from_millis(50);
/// What is written is saved this often.
const AUTOSAVE: Duration = Duration::from_secs(10);

/// The interface, until the user quits.
pub fn run(engine: Arc<Engine>, events: Receiver<Event>) -> std::io::Result<()> {
    let (mut terminal, picker) = terminal::init();
    let mut app = App::new(engine, events);
    app.notify = crate::notify::show;
    app.show_file = crate::reveal::show;
    app.picker = picker;
    let result = (|| {
        let (mut draw, mut saved) = (true, Instant::now());
        while !app.quit {
            if draw { terminal.draw(|f| view::draw(f, &mut app))?; }
            draw = app.listen();
            if event::poll(TICK)? {
                match event::read()? {
                    Input::Key(k) if k.kind != KeyEventKind::Release => app.key(k),
                    Input::Mouse(m) => app.mouse(m),
                    Input::Paste(text) => app.paste(&text),
                    _ => {}
                }
                draw = true;
            }
            if saved.elapsed() > AUTOSAVE { if !app.editing_file() { app.save_draft(); } saved = Instant::now(); }
            if let Some(text) = app.clipboard.take() { terminal::copy(&text)?; }
        }
        Ok(())
    })();
    terminal::restore();
    // The mails that wait leave now
    if app.running > 0 { println!("{}", app.t("sending")); }
    if !app.engine.finish_sending() { eprintln!("{}. {}", app.t("not_sent_title"), app.t("not_sent_body")); }
    result
}

#[cfg(test)]
mod tests;
