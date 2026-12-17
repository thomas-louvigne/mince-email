//! The mail read: opened, answered, its attachments and conversation; what is
//! done to the mails.

use super::popup::{Choice, Command, Popup};
use super::state::{App, Entry, Focus, Reading, Source};
use crate::writing;
use mince_core::wire::Action;
use mince_backend::Error;
use mince_core::compose::Draft;
use mince_core::mail::{FolderKind, MailId};

impl App {
    /// The mail `id` shown, marked read when the settings say so.
    pub fn read(&mut self, id: &MailId) {
        let Some(reading) = self.load(id) else { return };
        self.tabs.rename(&reading.mail.envelope.subject);
        self.reading = Some(reading);
        self.focus = Focus::Reader;
    }

    /// The mail `id` with its conversation.
    pub fn load(&mut self, id: &MailId) -> Option<Reading> {
        let opened = self.engine.open_as_text(id);
        let (mail, format) = self.ok(opened)?;
        let thread = self.engine.conversation(&mail.envelope).unwrap_or_default();
        let thread_at = thread.iter().position(|e| e.message_id == mail.envelope.message_id).unwrap_or(0);
        if self.settings.mark_read && !mail.envelope.flags.seen { self.act(id.clone(), Action::Seen(true)); }
        Some(Reading { mail, format, scroll: 0, thread, thread_at, attachment_at: 0 })
    }

    /// `action` done to a mail in the background.
    pub fn act(&mut self, id: MailId, action: Action) {
        let gone = !matches!(action, Action::Seen(_) | Action::Star(_));
        self.job({ let id = id.clone(); move |e| e.act(&id, action) }, move |app, r| {
            if app.ok(r).is_none() { return; }
            if app.reading.as_ref().is_some_and(|r| r.mail.envelope.id == id) {
                if gone && app.tabs.at() > 0 { app.close_tab(); }
                else if gone { app.reading = None; if app.focus != Focus::Compose { app.focus = Focus::Mails; } }
                else if let (Some(r), Ok(m)) = (&mut app.reading, app.engine.open(&id, false)) { r.mail.envelope.flags = m.envelope.flags; }
            }
            if gone { app.tabs.forget(|k| k.mail().is_none_or(|e| e.id != id)); }
            app.refresh();
        });
    }

    /// The current mail deleted: asked first when it is for good.
    pub fn delete(&mut self) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        let in_trash = self.entries.iter().any(|e| matches!(e, Entry::Folder(f) if f.account == id.account && f.name == id.folder && f.kind == FolderKind::Trash));
        if in_trash { self.popup = Some(Popup::Confirm { text: self.t("delete_for_good"), then: Command::Delete(id) }); } else { self.act(id, Action::Delete); }
    }

    /// The folders the current mail can go to.
    pub fn choose_folder(&mut self) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        let items = self.entries.iter().filter_map(|e| match e {
            Entry::Folder(f) if f.account == id.account && f.name != id.folder => Some((f.label.clone(), Command::Move(id.clone(), f.name.clone()))),
            _ => None,
        }).collect();
        self.popup = Some(Popup::Choose(Choice::new(&self.t("move_to"), items)));
    }

    // Writing from a mail

    pub fn reply(&mut self, all: bool) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        self.write(writing::reply(&self.engine, &self.texts, &id, all));
    }

    pub fn forward(&mut self) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        self.write(writing::forward(&self.engine, &self.texts, &id));
    }

    fn write(&mut self, draft: Result<Draft, Error>) { if let Some(d) = self.ok(draft) { self.compose(d, None); } }

    // Files

    pub fn keep(&mut self) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        let kept = self.engine.keep(&id, self.settings.recent_format);
        if let Some(path) = self.ok(kept) { self.say_with("saved_in", &[("path", &path.display().to_string())]); }
    }

    /// The attachments saved in the downloads: the chosen one from their frame, else all.
    pub fn save_attachments(&mut self) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        let one = self.reading.as_ref().filter(|_| self.focus == Focus::Attachments).map(|r| r.attachment_at);
        let dir = self.engine.paths.downloads.clone();
        let saved = self.engine.save_attachments(&id, one, &dir);
        if let Some(saved) = self.ok(saved) && let Some(first) = saved.first() {
            let shown = if saved.len() == 1 { first } else { &dir };
            self.say_with("saved_in", &[("path", &shown.display().to_string())]);
        }
    }

    /// The mails found for `query`.
    pub fn search(&mut self, query: &str) {
        if query.trim().is_empty() { return; }
        self.focus = Focus::Mails;
        self.show(Source::Search(query.into()));
    }
}
