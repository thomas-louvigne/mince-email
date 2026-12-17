//! The text as a text area shows it: without what the folds hide, its places
//! counted in UTF-16 units as browsers count them.

use super::{Change, Editor};

impl Editor {
    /// The text without what is folded.
    pub fn shown(&self) -> String { (0..self.text.len()).filter(|&i| !self.hidden(i)).map(|i| self.text[i]).collect() }

    fn hidden(&self, i: usize) -> bool { self.folds.iter().any(|&(a, b)| a <= i && i < b) }

    /// The place `at` of the text, in the text shown.
    pub fn to_shown(&self, at: usize) -> usize { (0..at.min(self.text.len())).filter(|&i| !self.hidden(i)).map(|i| self.text[i].len_utf16()).sum() }

    /// The place `at` of the text shown, in the text: before what is folded there.
    pub fn from_shown(&self, at: usize) -> usize {
        let mut left = at;
        let mut last = 0;
        for i in (0..self.text.len()).filter(|&i| !self.hidden(i)) {
            let n = self.text[i].len_utf16();
            if left < n { return if left == 0 && self.folds.iter().any(|f| f.0 == last) { last } else { i }; }
            left -= n;
            last = i + 1;
        }
        last
    }

    /// The selection made in the text area, `cursor` its moving end.
    pub fn select_shown(&mut self, mark: usize, cursor: usize) {
        if (self.to_shown(self.cursor), self.mark.map(|m| self.to_shown(m))) == (cursor, (mark != cursor).then_some(mark)) { return; }
        self.cursor = self.from_shown(cursor);
        self.mark = (mark != cursor).then(|| self.from_shown(mark));
        self.goal = None;
        self.last = None;
    }

    /// The text area now shows `new` (a text dropped, an accent composed, a word
    /// corrected): what differs is changed in the text.
    pub fn retype(&mut self, new: &str) {
        let (old, new): (Vec<char>, Vec<char>) = (self.shown().chars().collect(), new.chars().collect());
        let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let end = old[same..].iter().rev().zip(new[same..].iter().rev()).take_while(|(a, b)| a == b).count();
        if same == old.len() && same == new.len() { return; }
        let units = |n: usize| old[..n].iter().map(|c| c.len_utf16()).sum();
        let (a, b) = (self.from_shown(units(same)), self.from_shown(units(old.len() - end)));
        let with: String = new[same..new.len() - end].iter().collect();
        let cursor = a + with.chars().count();
        self.replace(a, b.max(a), &with, cursor, Change::Other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    fn folded() -> Editor {
        let mut e = Editor::new(Format::Org, "* A😀\nhid\n* B");
        e.folds = vec![(4, 8)];
        e
    }

    #[test]
    fn places_go_both_ways() {
        let e = folded();
        assert_eq!(e.shown(), "* A😀\n* B");
        assert_eq!([0, 4, 6, 8, 9].map(|i| e.to_shown(i)), [0, 5, 5, 5, 6]);
        assert_eq!([0, 3, 5, 6, 99].map(|i| e.from_shown(i)), [0, 3, 4, 9, 12]);
    }

    #[test]
    fn what_the_area_changes_is_changed() {
        let mut e = folded();
        e.retype("* A😀\n* Bé");
        assert_eq!((e.text().as_str(), e.cursor, e.folds.len()), ("* A😀\nhid\n* Bé", 13, 1));
        e.retype("* A😀\n* Bé");
        assert!(e.action("undo", 1));
        assert_eq!(e.text(), "* A😀\nhid\n* B");
        let mut e = Editor::new(Format::Org, "aXa");
        e.retype("aa");
        assert_eq!((e.text().as_str(), e.cursor), ("aa", 1));
    }

    #[test]
    fn selections() {
        let mut e = folded();
        e.select_shown(6, 7);
        assert_eq!((e.mark, e.cursor), (Some(9), 10));
        e.select_shown(2, 2);
        assert_eq!((e.mark, e.cursor), (None, 2));
    }
}
