//! The mail read: opened, answered, its attachments and conversation.

use super::state::{App, Focus, Reading, Source};
use crate::writing;
use mince_backend::Error;
use mince_core::compose::Draft;
use mince_core::mail::MailId;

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
        let (mut mail, format) = self.ok(opened)?;
        let thread = self.engine.conversation(&mail.envelope).unwrap_or_default();
        let thread_at = thread.iter().position(|e| e.message_id == mail.envelope.message_id).unwrap_or(0);
        if self.settings.mark_read && !mail.envelope.flags.seen {
            mail.envelope.flags.seen = true;
            self.job({ let id = id.clone(); move |e| e.mark_read(&id) }, |app, r| { app.ok(r); app.refresh(); });
        }
        Some(Reading { mail, format, scroll: 0, thread, thread_at, attachment_at: 0 })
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
