//! Mails dragged by the mouse from the list to a folder.

use super::state::{App, Entry, Focus, Source};
use mince_core::list::{behind, dropped};
use mince_core::mail::{Envelope, Folder, MailId};
use mince_core::wire::Action;
use ratatui::layout::Position;

/// What the button of the mouse holds.
pub struct Held {
    mails: Vec<Envelope>,
    from: Position,
    /// Away from its line: it is no click.
    pub moved: bool,
    /// The line of the folders under the mouse, when the mails can go there.
    pub over: Option<usize>,
}

impl App {
    /// The button pressed on the line of the cursor: it holds the mails selected when the line is one of them.
    pub fn grab(&mut self, from: Position) {
        let line: Vec<Envelope> = behind(&self.mails, &self.rows, self.row_at..=self.row_at).into_iter().map(|i| self.mails[i].clone()).collect();
        let picked = line.iter().any(|e| self.picked.contains(&e.id));
        let mails = if picked { self.mails.iter().filter(|e| self.picked.contains(&e.id)).cloned().collect() } else { line };
        self.held = Some(Held { mails, from, moved: false, over: None });
    }

    pub fn drag_to(&mut self, here: Position) {
        let Some(mut held) = self.held.take().filter(|_| self.source != Source::Drafts) else { return };
        held.moved |= here.y != held.from.y || here.x.abs_diff(held.from.x) > 2;
        let line = self.areas.iter().find(|(a, f)| *f == Focus::Folders && a.contains(here)).map(|(a, _)| (here.y - a.y) as usize + self.folder_list.offset());
        held.over = line.filter(|i| self.dropping(&held.mails, *i).is_some());
        if held.moved {
            let what = match held.mails.as_slice() { [one] => one.subject.clone(), m => self.texts.with("mails_count", &[("count", &m.len().to_string())]) };
            let to = held.over.and_then(|i| self.folder_at(i)).map_or("…".to_string(), |f| f.label.clone());
            self.status = (format!("{what} → {to}"), false);
        }
        self.held = Some(held);
    }

    fn folder_at(&self, line: usize) -> Option<&Folder> { if let Some(Entry::Folder(f)) = self.entries.get(line) { Some(f) } else { None } }

    fn dropping(&self, mails: &[Envelope], line: usize) -> Option<(Vec<MailId>, Action)> {
        let folders: Vec<Folder> = self.folders().cloned().collect();
        dropped(&folders, self.folder_at(line)?, mails)
    }

    /// The button up: the mails go to the folder under it; without a move, it was a click.
    pub fn let_go(&mut self) {
        let Some(held) = self.held.take() else { return };
        if !held.moved { return self.open_here(); }
        self.status = Default::default();
        if let Some((ids, action)) = held.over.and_then(|i| self.dropping(&held.mails, i)) { self.act(ids, action); }
    }
}
