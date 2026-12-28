//! Mails dragged by the mouse from the list to a folder, and tags to another.

use super::state::{App, Entry, Focus, Source};
use mince_core::drag::{Dropped, Holding};
use mince_core::folders::own_name;
use mince_core::list::behind;
use mince_core::mail::{short, Envelope, Folder};
use ratatui::layout::Position;

/// What the button of the mouse holds.
pub struct Held {
    what: Holding,
    from: Position,
    /// Away from its line: it is no click.
    pub moved: bool,
    /// The line of the folders under the mouse, when it can go there.
    pub over: Option<usize>,
}

impl App {
    /// The button pressed on the line of the cursor: it holds the mails selected when the line is one of them.
    pub fn grab(&mut self, from: Position) {
        let line: Vec<Envelope> = behind(&self.mails, &self.rows, self.row_at..=self.row_at).into_iter().map(|i| self.mails[i].clone()).collect();
        let picked = line.iter().any(|e| self.picked.contains(&e.id));
        let mails = if picked { self.mails.iter().filter(|e| self.picked.contains(&e.id)).cloned().collect() } else { line };
        self.held = Some(Held { what: Holding::Mails(mails), from, moved: false, over: None });
    }

    /// The button pressed on a line of the folders; false when it is no tag.
    pub fn grab_tag(&mut self, line: usize, from: Position) -> bool {
        let Some(Entry::Folder(f)) = self.entries.get(line).filter(|e| matches!(e, Entry::Folder(f) if f.tag().is_some())) else { return false };
        self.held = Some(Held { what: Holding::Tag(f.clone()), from, moved: false, over: None });
        true
    }

    /// The name of the folder without those it is in.
    pub fn name_alone(&self, f: &Folder) -> String {
        let all: Vec<Folder> = self.folders().cloned().collect();
        short(own_name(&all, f)).to_string()
    }

    pub fn drag_to(&mut self, here: Position) {
        let Some(mut held) = self.held.take().filter(|h| self.source != Source::Drafts || matches!(h.what, Holding::Tag(_))) else { return };
        held.moved |= here.y != held.from.y || here.x.abs_diff(held.from.x) > 2;
        let line = self.areas.iter().find(|(a, f)| *f == Focus::Folders && a.contains(here)).map(|(a, _)| (here.y - a.y) as usize + self.folder_list.offset());
        held.over = line.filter(|i| self.dropping(&held.what, *i).is_some());
        if held.moved {
            let what = match &held.what {
                Holding::Tag(f) => self.name_alone(f),
                Holding::Mails(m) => match m.as_slice() { [one] => one.subject.clone(), m => self.texts.with("mails_count", &[("count", &m.len().to_string())]) },
            };
            let to = held.over.and_then(|i| self.entries.get(i)).map_or("…".to_string(), |e| match e { Entry::Folder(f) => self.folder_title(f), Entry::Account(name) => name.clone(), _ => String::new() });
            self.status = (format!("{what} → {to}"), false);
        }
        self.held = Some(held);
    }

    fn dropping(&self, what: &Holding, line: usize) -> Option<Dropped> {
        let (account, name) = match self.entries.get(line)? { Entry::Folder(f) => (&f.account, f.name.as_str()), Entry::Account(a) => (a, ""), _ => return None };
        let folders: Vec<Folder> = self.folders().cloned().collect();
        what.on(&folders, account, name)
    }

    /// The button up: what it held goes to the folder under it; without a move, it was a click.
    pub fn let_go(&mut self) {
        let Some(held) = self.held.take() else { return };
        if !held.moved {
            if let Holding::Mails(_) = held.what { return self.open_here(); }
            let line = self.areas.iter().find(|(a, f)| *f == Focus::Folders && a.contains(held.from)).map(|(a, _)| (held.from.y - a.y) as usize + self.folder_list.offset());
            if line.is_some_and(|i| self.open_entry(i)) { self.focus = Focus::Mails; }
            return;
        }
        self.status = Default::default();
        match held.over.and_then(|i| self.dropping(&held.what, i)) { Some(Dropped::Mails(ids, action)) => self.act(ids, action), Some(Dropped::Tag(f, into)) => self.move_folder(f, into), None => {} }
    }
}
