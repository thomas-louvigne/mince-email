//! The tabs: the mailbox, the mails opened aside, the settings, the contacts.

use super::popup::Popup;
use super::settings::Panel;
use super::state::{App, Focus, Reading};
use mince_core::mail::{Envelope, MailId};
use mince_core::tabs::Kind;

/// What a tab shows, kept while it is behind.
pub enum Kept { Reading(Box<Reading>), Settings(Box<Panel>) }

impl Kept {
    pub fn mail(&self) -> Option<&Envelope> { match self { Kept::Reading(r) => Some(&r.mail.envelope), Kept::Settings(_) => None } }
}

impl App {
    pub fn in_settings(&self) -> bool { *self.tabs.kind() == Kind::Settings }

    /// Whether the tab in front is the one where a mail is being written.
    pub fn writing_here(&self) -> bool { self.compose.is_some() && self.tabs.id() == self.writing_in }

    pub fn go_tab(&mut self, to: usize) {
        let leaving = match self.popup.take() { Some(Popup::Settings(p)) => Some(Kept::Settings(p)), _ => self.reading.take().map(|r| Kept::Reading(Box::new(r))) };
        let kept = self.tabs.go(to, leaving);
        self.shown(kept);
    }

    /// The tab now in front shows `kept`, with the keyboard.
    fn shown(&mut self, kept: Option<Kept>) {
        (self.popup, self.reading) = match kept { Some(Kept::Settings(p)) => (Some(Popup::Settings(p)), None), Some(Kept::Reading(r)) => (None, Some(*r)), None => (None, None) };
        self.focus = if self.writing_here() { Focus::Compose } else if self.reading.is_some() { Focus::Reader } else { Focus::Mails };
        self.keep_tab_open();
    }

    /// After a question asked over them, the settings and the contacts are still in their tab.
    pub fn keep_tab_open(&mut self) {
        if self.in_settings() && self.popup.is_none() { self.popup = Some(Popup::Settings(Box::default())); }
        if self.in_contacts() && self.popup.is_none() { self.popup = Some(Popup::Contacts); }
    }

    /// The tab in front closed; the mail written there goes to the drafts.
    pub fn close_tab(&mut self) {
        let id = self.tabs.id();
        if self.writing_here() { self.close_compose(); }
        // It could not be saved, or the tab went with the file
        if self.writing_here() || self.tabs.id() != id { return; }
        self.drop_tab(self.tabs.at());
    }

    /// The tab `at` gone, with what it showed when it was in front.
    pub fn drop_tab(&mut self, at: usize) {
        if at == self.tabs.at() { self.popup = None; self.reading = None; }
        if let Some(kept) = self.tabs.close(at) { self.shown(kept); }
    }

    /// The mail `id` in a tab behind.
    pub fn open_in_tab(&mut self, id: &MailId) {
        if let Some(r) = self.load(id) { self.tabs.add(Kind::Mail(r.mail.envelope.subject.clone()), Some(Kept::Reading(Box::new(r)))); }
    }

    pub fn open_settings(&mut self) {
        let there = self.tabs.kinds().position(|k| *k == Kind::Settings);
        let at = there.unwrap_or_else(|| self.tabs.add(Kind::Settings, None));
        if at != self.tabs.at() { self.go_tab(at); }
    }

    /// The names of the tabs, short enough to be several.
    pub fn tab_names(&self) -> Vec<String> {
        self.tabs.kinds().map(|k| match k {
            Kind::Mailbox => self.t("tab_mailbox"), Kind::Settings => self.t("action_open_settings"), Kind::Contacts => self.t("action_open_contacts"), Kind::Update => self.t("tab_update"), Kind::Mail(name) | Kind::File(name) => super::view::cut(name, 24),
        }).collect()
    }

    /// The tab whose name is drawn at `column` of the bar.
    pub fn tab_at(&self, column: usize) -> Option<usize> {
        use unicode_width::UnicodeWidthStr;
        let mut left = 0;
        // A blank on each side, a rule between two
        self.tab_names().iter().position(|n| { left += n.width() + 3; column < left })
    }
}
