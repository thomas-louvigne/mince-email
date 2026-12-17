//! Where the frames go: three columns before and after the mail shown, each
//! holding frames one above the other, in the order chosen.

use serde::{Deserialize, Serialize};

/// A frame that can be placed in a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frame {
    /// Write, synchronise, settings.
    Actions,
    /// The accounts and their folders.
    Folders,
    /// The mails of the folder.
    Mails,
    /// The other mails of the conversation.
    Thread,
    Attachments,
    /// The main shortcuts of the place in use.
    Shortcuts,
}

impl Frame {
    pub const ALL: [Frame; 6] = [Frame::Actions, Frame::Folders, Frame::Mails, Frame::Thread, Frame::Attachments, Frame::Shortcuts];

    /// The key of its name in the translations.
    pub fn label(self) -> &'static str {
        match self {
            Frame::Actions => "frame_actions", Frame::Folders => "frame_folders", Frame::Mails => "frame_mails",
            Frame::Thread => "frame_thread", Frame::Attachments => "frame_attachments", Frame::Shortcuts => "frame_shortcuts",
        }
    }

    /// Whether it takes a share of the height of its column (a list), rather
    /// than only the height of its content.
    pub fn grows(self) -> bool { matches!(self, Frame::Folders | Frame::Mails | Frame::Thread) }

    fn usual(self) -> Column {
        match self {
            Frame::Actions | Frame::Folders => Column::Left,
            Frame::Mails => Column::Middle,
            Frame::Thread | Frame::Attachments | Frame::Shortcuts => Column::Right,
        }
    }
}

/// A column: on the left, between it and the mail, on the right of the mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column { Left, Middle, Right }

impl Column {
    pub const ALL: [Column; 3] = [Column::Left, Column::Middle, Column::Right];
}

/// How a frame is moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move { Up, Down, Before, After }

/// The frames of each column, top to bottom, and those not shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub left: Vec<Frame>,
    pub middle: Vec<Frame>,
    pub right: Vec<Frame>,
    pub hidden: Vec<Frame>,
}

impl Layout {
    /// The layout to start with.
    pub fn usual() -> Self {
        let mut l = Self { hidden: vec![Frame::Shortcuts], ..Self::default() };
        l.complete();
        l
    }

    pub fn column(&self, c: Column) -> &[Frame] {
        match c { Column::Left => &self.left, Column::Middle => &self.middle, Column::Right => &self.right }
    }

    fn column_mut(&mut self, c: Column) -> &mut Vec<Frame> {
        match c { Column::Left => &mut self.left, Column::Middle => &mut self.middle, Column::Right => &mut self.right }
    }

    /// The frames shown in the column `c`.
    pub fn shown(&self, c: Column) -> Vec<Frame> {
        self.column(c).iter().copied().filter(|f| !self.hidden.contains(f)).collect()
    }

    /// Each frame in exactly one place: repeats dropped, and a frame in no column
    /// (one added by a later version) at the end of its usual one.
    pub fn complete(&mut self) {
        let mut seen = vec![];
        for c in Column::ALL {
            self.column_mut(c).retain(|f| if seen.contains(f) { false } else { seen.push(*f); true });
        }
        for f in Frame::ALL { if !seen.contains(&f) { self.column_mut(f.usual()).push(f); } }
    }

    /// Move `frame`; nothing when it can't go further.
    pub fn move_frame(&mut self, frame: Frame, how: Move) {
        let Some((c, i)) = (0..3).find_map(|c| self.column(Column::ALL[c]).iter().position(|f| *f == frame).map(|i| (c, i))) else { return };
        let column = self.column_mut(Column::ALL[c]);
        match how {
            Move::Up if i > 0 => column.swap(i, i - 1),
            Move::Down if i + 1 < column.len() => column.swap(i, i + 1),
            Move::Before | Move::After => {
                let Some(&to) = (if how == Move::After { Some(c + 1) } else { c.checked_sub(1) }).and_then(|to| Column::ALL.get(to)) else { return };
                column.remove(i);
                self.column_mut(to).push(frame);
            }
            _ => {}
        }
    }

    /// `frame` put before `other`, in its column.
    pub fn put_before(&mut self, frame: Frame, other: Frame) {
        if frame == other { return; }
        for c in Column::ALL { self.column_mut(c).retain(|f| *f != frame); }
        for c in Column::ALL {
            let column = self.column_mut(c);
            if let Some(i) = column.iter().position(|f| *f == other) { return column.insert(i, frame); }
        }
    }

    pub fn toggle(&mut self, frame: Frame) {
        match self.hidden.iter().position(|f| *f == frame) {
            Some(i) => { self.hidden.remove(i); }
            None => self.hidden.push(frame),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_once() {
        let mut l = Layout { left: vec![Frame::Mails, Frame::Mails], right: vec![Frame::Mails, Frame::Folders], ..Layout::default() };
        l.complete();
        assert_eq!(l.left, [Frame::Mails, Frame::Actions]);
        assert_eq!(l.right, [Frame::Folders, Frame::Thread, Frame::Attachments, Frame::Shortcuts]);
        assert!(Frame::Mails.grows() && !Frame::Actions.grows());
        assert!(Frame::ALL.iter().all(|f| f.label().starts_with("frame_")));
    }

    #[test]
    fn moved_and_hidden() {
        let mut l = Layout::usual();
        assert_eq!(l.shown(Column::Right), [Frame::Thread, Frame::Attachments]);
        l.move_frame(Frame::Folders, Move::Up);
        l.move_frame(Frame::Folders, Move::Up);
        assert_eq!(l.left, [Frame::Folders, Frame::Actions]);
        l.move_frame(Frame::Folders, Move::Down);
        l.move_frame(Frame::Folders, Move::Down);
        assert_eq!(l.left, [Frame::Actions, Frame::Folders]);
        l.move_frame(Frame::Folders, Move::Before);
        l.move_frame(Frame::Folders, Move::After);
        assert_eq!(l.middle, [Frame::Mails, Frame::Folders]);
        l.toggle(Frame::Mails);
        assert_eq!(l.shown(Column::Middle), [Frame::Folders]);
        l.toggle(Frame::Mails);
        assert_eq!(l.shown(Column::Middle).len(), 2);
    }

    #[test]
    fn dropped_on_another() {
        let mut l = Layout::usual();
        l.put_before(Frame::Thread, Frame::Mails);
        assert_eq!(l.middle, [Frame::Thread, Frame::Mails]);
        l.put_before(Frame::Mails, Frame::Mails);
        l.put_before(Frame::Mails, Frame::Thread);
        assert_eq!(l.middle, [Frame::Mails, Frame::Thread]);
    }
}
