//! The search, in the line over the list: what is typed there is looked for at once.

use super::input::{self, Input};
use super::state::{App, Focus, Source};
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::query::Query;

impl App {
    /// The keyboard to the field of the search, its list in view.
    pub fn start_search(&mut self) {
        if self.tabs.at() > 0 { self.go_tab(0); }
        // In the place of the list
        if !self.settings.beside {
            if self.writing_here() { if !self.save_draft() { return; } self.compose = None; }
            self.reading = None;
        }
        self.focus = Focus::Mails;
        self.finding = Some(Input::from(self.searched()));
    }

    /// What the list shown was searched with.
    pub fn searched(&self) -> &str { if let Source::Search(q) = &self.source { q } else { "" } }

    pub fn finding_key(&mut self, key: &KeyEvent) {
        let Some(mut input) = self.finding.take() else { return };
        match key.code {
            KeyCode::Esc => self.leave_search(),
            // To the mails found
            KeyCode::Enter | KeyCode::Down | KeyCode::Tab => {}
            _ => { input::press(&mut input, key); self.find(input); }
        }
    }

    pub fn paste_in_search(&mut self, text: &str) {
        if let Some(mut input) = self.finding.take() { input::paste(&mut input, text); self.find(input); }
    }

    /// The mails found by what is typed; nothing typed, those shown before.
    fn find(&mut self, input: Input) {
        let text = input.value();
        if text.trim().is_empty() { self.leave_search(); }
        // A filter still without its value looks for nothing
        else if text != self.searched() && !Query::parse(text).is_empty() { self.show(Source::Search(text.into())); }
        self.finding = Some(input);
    }
}
