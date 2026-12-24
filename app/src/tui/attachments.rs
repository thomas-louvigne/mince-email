//! The attachments of the mail read: saved where the user wants, shown in their
//! folder, looked at in the place of the mail.

use super::popup::{Ask, Popup};
use super::state::{App, Focus};
use mince_core::mail::{Attachment, MailId};
use ratatui_image::protocol::StatefulProtocol;
use std::path::PathBuf;

/// An attachment: its mail and its place there.
pub type Which = (MailId, usize);

/// The attachment looked at.
pub struct Look { of: Which, pub picture: Picture }

pub enum Picture { Awaited, Drawn(Box<StatefulProtocol>), Failed }

impl App {
    /// The attachment under the cursor, when its frame has the keyboard.
    pub fn attachment(&self) -> Option<&Attachment> {
        let r = self.reading.as_ref().filter(|_| self.focus == Focus::Attachments)?;
        r.mail.attachments.get(r.attachment_at)
    }

    /// Where to save the attachments is asked: the chosen one from their frame, else all.
    pub fn save_attachments(&mut self) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        let one = self.attachment().map(|a| a.index);
        self.popup = Some(Popup::ask(self.t("save_where"), Ask::SaveIn(id, one), &self.engine.downloads().display().to_string()));
    }

    /// The attachments saved in the folder typed.
    pub fn save_in(&mut self, id: MailId, one: Option<usize>, folder: &str) {
        let dir = mince_backend::config::typed(folder).unwrap_or_else(|| self.engine.downloads());
        let saved = self.engine.download(&id, one, &dir);
        let Some(saved) = self.ok(saved) else { return };
        self.settings = self.engine.settings();
        let Some(first) = saved.first() else { return };
        let shown = if saved.len() == 1 { first } else { &dir };
        let told = self.texts.with("saved_in", &[("path", &shown.display().to_string())]);
        self.status = (format!("{told} · {}", self.with_shortcut("show_in_folder")), false);
        self.saved.extend(saved.into_iter().enumerate().map(|(i, path)| ((id.clone(), one.unwrap_or(i)), path)));
    }

    /// The attachment under the cursor shown in its folder, else one of the mail that was saved.
    pub fn show_in_folder(&mut self) {
        let Some(id) = self.current().map(|e| e.id.clone()) else { return };
        let one = self.attachment().map(|a| a.index);
        let path: Option<PathBuf> = self.saved.iter().filter(|((of, i), _)| *of == id && one.is_none_or(|o| o == *i)).min_by_key(|((_, i), _)| *i).map(|(_, p)| p.clone());
        let Some(path) = path else { return self.error_text("nothing_saved", "") };
        let shown = (self.show_file)(&path);
        self.ok(shown);
    }

    /// The attachment under the cursor drawn in the background, if it can be; whether it can.
    pub fn look(&mut self) -> bool {
        let Some(index) = self.attachment().filter(|a| a.preview().is_some()).map(|a| a.index) else { return false };
        let Some(id) = self.reading.as_ref().map(|r| r.mail.envelope.id.clone()) else { return false };
        let of = (id.clone(), index);
        if self.looked.as_ref().is_some_and(|l| l.of == of) { return true; }
        self.looked = Some(Look { of: of.clone(), picture: Picture::Awaited });
        self.job(move |e| e.preview(&id, index), move |app, drawn| {
            // The cursor may be on another one by now
            let picker = &app.picker;
            if let Some(l) = app.looked.as_mut().filter(|l| l.of == of) {
                l.picture = drawn.map_or(Picture::Failed, |p| Picture::Drawn(Box::new(picker.new_resize_protocol(p))));
            }
        });
        true
    }
}
