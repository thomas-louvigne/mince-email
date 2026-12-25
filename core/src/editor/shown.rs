//! The text as a text area shows it: without what the folds hide, its places
//! counted in UTF-16 units as browsers count them.

use super::{Change, Editor};
use crate::images::is_image;
use crate::links;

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

    /// For each line, the images of `files` it shows, by their places there: those the user joined, as
    /// when the mail is sent. A text quoted from a stranger may name any other file.
    pub fn pictures(&self, files: &[String]) -> Vec<Vec<usize>> {
        let links: Vec<(usize, String)> = files.iter().enumerate().filter(|(_, f)| is_image(f)).map(|(i, f)| (i, links::write(self.format, f, "", true))).collect();
        self.text().split('\n').map(|line| links.iter().filter(|(_, l)| line.contains(l.as_str())).map(|(i, _)| *i).collect()).collect()
    }

    /// The word at `at`, else what stands there between two words; all as the text area counts.
    pub fn word_shown(&self, at: usize) -> (usize, usize) {
        let kind = |c: char| if c == '\n' { 0 } else if c.is_alphanumeric() || c == '_' { 1 } else if c.is_whitespace() { 2 } else { 3 };
        self.around(at, |a, b| kind(a) == kind(b) && kind(a) != 0)
    }

    /// The line at `at`, as the text area counts.
    pub fn line_shown(&self, at: usize) -> (usize, usize) { self.around(at, |a, b| a != '\n' && b != '\n') }

    /// From `at`, as far as each char goes `with` the one there; at the end of a line, with the one before.
    fn around(&self, at: usize, with: impl Fn(char, char) -> bool) -> (usize, usize) {
        let text: Vec<char> = self.shown().chars().collect();
        let units = |n: usize| text[..n].iter().map(|c| c.len_utf16()).sum::<usize>();
        let mut here = 0;
        while here < text.len() && units(here + 1) <= at { here += 1; }
        if here > 0 && text.get(here).is_none_or(|c| *c == '\n') && text[here - 1] != '\n' { here -= 1; }
        let Some(&c) = text.get(here).filter(|c| **c != '\n') else { return (at, at) };
        let start = here - text[..here].iter().rev().take_while(|b| with(c, **b)).count();
        let end = here + text[here..].iter().take_while(|b| with(c, **b)).count();
        (units(start), units(end))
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
    fn words_and_lines() {
        let e = Editor::new(Format::Org, "* Été 😀 ok\n\nun, deux");
        assert_eq!([2, 4, 5, 6, 9, 10, 11].map(|at| e.word_shown(at)), [(2, 5), (2, 5), (5, 6), (6, 8), (9, 11), (9, 11), (9, 11)]);
        assert_eq!([12, 14, 15, 21].map(|at| e.word_shown(at)), [(12, 12), (13, 15), (15, 16), (17, 21)]);
        assert_eq!([0, 11, 12, 15, 21].map(|at| e.line_shown(at)), [(0, 11), (0, 11), (12, 12), (13, 21), (13, 21)]);
        assert_eq!(Editor::new(Format::Org, "").word_shown(0), (0, 0));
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
