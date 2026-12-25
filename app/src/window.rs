//! The window: the events of the engine passed on to it, and what it asks.

use crate::notify;
use mince_backend::{Engine, Event};
use mince_core::i18n::Texts;
use mince_core::wire::Told;
use std::sync::{mpsc::Receiver, Arc};
use tauri::{AppHandle, Emitter, Manager, Runtime, WindowEvent};

mod commands;

/// The language in use.
fn texts(engine: &Engine) -> Texts { engine.files.texts(&engine.settings().language) }

/// What the window is told of an event; the new mails are told by the desktop.
fn told(engine: &Engine, event: Event, show: fn(&str, &str)) -> Told {
    match event {
        Event::Changed => Told::Changed,
        Event::Contacts => Told::Contacts,
        Event::Importing(done, all) => Told::Importing(done, all),
        Event::Syncing(account, on) => Told::Syncing(account, on),
        Event::Failed(account, e) => Told::Failed(account, e.into()),
        Event::New(mails) => {
            if engine.settings().notifications { let (title, body) = notify::news(&texts(engine), &mails); show(&title, &body); }
            Told::Changed
        }
    }
}

/// The end of the program, once the mails that wait have left.
fn leave<R: Runtime>(app: &AppHandle<R>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for (_, w) in app.webview_windows() { let _ = w.hide(); }
        let engine = app.state::<Arc<Engine>>();
        if !engine.finish_sending() {
            let t = texts(&engine);
            notify::show(t.get("not_sent_title"), t.get("not_sent_body"));
            // It is shown from a thread, which would end with the program
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        app.exit(0);
    });
}

/// The window, until it is closed.
pub fn run(engine: Arc<Engine>, events: Receiver<Event>) -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(engine.clone())
        .setup(move |app| {
            let app = app.handle().clone();
            std::thread::spawn(move || for e in events { let _ = app.emit("told", told(&engine, e, notify::show)); });
            Ok(())
        })
        .on_window_event(|window, event| if let WindowEvent::CloseRequested { api, .. } = event {
            // The window saves what is written, then quits; stuck, it is closed all the same
            api.prevent_close();
            let _ = window.emit("told", Told::Closing);
            let app = window.app_handle().clone();
            std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_secs(3)); leave(&app); });
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
}

#[cfg(test)]
mod tests;
