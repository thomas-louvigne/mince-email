//! Vi's modes: normal (a command per key, with counts and the operators `d`, `c`
//! and `y` on a motion), insert, visual. The keys are in the shortcuts
//! (`keybindings::ViAction`); here is what they do.

use super::*;
use crate::keybindings::ViAction;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
}

/// The state of vi's modes.
#[derive(Debug, Clone, Default)]
pub struct Vi {
    pub mode: Mode,
    count: Option<usize>,
    /// The operator waiting for its motion, and the count typed before it.
    operator: Option<(ViAction, usize)>,
    /// Where the visual selection started.
    anchor: usize,
    /// The text last deleted or yanked, and whether it is whole lines.
    register: (String, bool),
}

/// Counts are typed by hand: no more than this many times.
const MAX_COUNT: usize = 10_000;

/// How far a motion takes an operator.
#[derive(PartialEq, Clone, Copy)]
enum Reach { Exclusive, Inclusive, Lines }

impl Editor {
    /// The mode of vi, when its profile is in use.
    pub fn vi_mode(&self) -> Option<Mode> { self.vi.as_ref().map(|v| v.mode) }

    /// A digit typed in normal or visual mode: part of a count. False for a `0`
    /// starting none, which is a command.
    pub fn vi_digit(&mut self, c: char) -> bool {
        let (Some(vi), Some(d)) = (&mut self.vi, c.to_digit(10)) else { return false };
        if vi.mode == Mode::Insert || (d == 0 && vi.count.is_none()) { return false; }
        vi.count = Some((vi.count.unwrap_or(0) * 10 + d as usize).min(MAX_COUNT));
        true
    }

    /// Escape: a count or an operator begun given up, back to the normal mode.
    /// False when there was nothing to leave.
    pub fn vi_escape(&mut self) -> bool {
        let Some(vi) = &mut self.vi else { return false };
        let was = vi.mode;
        let begun = vi.count.take().is_some() | vi.operator.take().is_some();
        vi.mode = Mode::Normal;
        self.mark = None;
        if was == Mode::Insert && self.cursor > line_start(&self.text, self.cursor) { self.cursor -= 1; }
        self.last = None;
        self.vi_settle();
        was != Mode::Normal || begun
    }

    /// The command `action` in normal or visual mode.
    pub fn vi_command(&mut self, action: ViAction) {
        use ViAction::*;
        let Some(vi) = &mut self.vi else { return };
        let typed = vi.count.take();
        let count = typed.unwrap_or(1);
        let visual = matches!(vi.mode, Mode::Visual | Mode::VisualLine);
        self.message = None;
        if let Some((operator, before)) = vi.operator.take() {
            return self.vi_operate(operator, action, typed.map(|n| n * before).or((before > 1).then_some(before)));
        }
        match action {
            Delete | Change | Yank if visual => {
                let (a, b, lines) = self.vi_selection();
                self.vi_apply(action, a, b, lines);
            }
            Delete | Change | Yank => { vi.operator = Some((action, count)); return; }
            Visual | VisualLine => {
                let mode = if action == Visual { Mode::Visual } else { Mode::VisualLine };
                if vi.mode == mode { self.vi_escape(); return; }
                if !visual { vi.anchor = self.cursor; }
                vi.mode = mode;
            }
            DeleteChar if visual => { let (a, b, lines) = self.vi_selection(); self.vi_apply(Delete, a, b, lines); }
            DeleteChar => {
                let end = (self.cursor + count).min(line_end(&self.text, self.cursor));
                self.vi_apply(Delete, self.cursor, end, false);
            }
            DeleteToEnd | ChangeToEnd => {
                let operator = if action == DeleteToEnd { Delete } else { Change };
                self.vi_apply(operator, self.cursor, line_end(&self.text, self.cursor), false);
            }
            Insert | InsertLineStart | Append | AppendLineEnd | OpenBelow | OpenAbove => self.vi_insert(action),
            PasteAfter | PasteBefore => self.vi_paste(action == PasteAfter, count),
            JoinLines => for _ in 0..count.max(2) - 1 { self.vi_join(); },
            Undo => for _ in 0..count { self.restore(true); },
            Redo => for _ in 0..count { self.restore(false); },
            Find => { self.find(true); return; }
            FindNext | FindPrevious => self.vi_find_again(action == FindNext),
            _ => if let Some((to, _)) = self.vi_motion(action, typed) { self.cursor = to; self.last = None; },
        }
        self.vi_settle();
    }

    /// `operator` (begun before) on what `action` covers: a motion, or the lines
    /// when it is the operator again (`dd`).
    fn vi_operate(&mut self, operator: ViAction, action: ViAction, count: Option<usize>) {
        use ViAction::*;
        let c = self.cursor;
        if action == operator {
            let last = (1..count.unwrap_or(1)).fold(line_end(&self.text, c), |end, _| line_end(&self.text, (end + 1).min(self.text.len())));
            return self.vi_apply(operator, line_start(&self.text, c), last, true);
        }
        // `cw` leaves the spaces after the word, as `ce`
        let on_word = self.text.get(c).is_some_and(|c| !c.is_whitespace());
        let motion = if (operator, action) == (Change, WordForward) && on_word { WordEnd } else { action };
        let Some((to, reach)) = self.vi_motion(motion, count) else { return };
        let (a, b) = (c.min(to), c.max(to));
        match reach {
            Reach::Lines => self.vi_apply(operator, line_start(&self.text, a), line_end(&self.text, b), true),
            Reach::Inclusive => self.vi_apply(operator, a, (b + 1).min(self.text.len()), false),
            // `dw` on the last word of a line keeps the line break
            Reach::Exclusive if action == WordForward => {
                let end = line_end(&self.text, a);
                self.vi_apply(operator, a, if b > end && a < end && count.unwrap_or(1) == 1 { end } else { b }, false);
            }
            Reach::Exclusive => self.vi_apply(operator, a, b, false),
        }
    }

    /// The visual selection: its range, and whether it is whole lines.
    fn vi_selection(&self) -> (usize, usize, bool) {
        let Some(vi) = &self.vi else { return (self.cursor, self.cursor, false) };
        let (a, b) = (vi.anchor.min(self.cursor), vi.anchor.max(self.cursor));
        if vi.mode == Mode::VisualLine { return (line_start(&self.text, a), line_end(&self.text, b), true); }
        (a, (b + 1).min(self.text.len()), false)
    }

    /// The selection to draw, in visual mode.
    pub fn vi_selected(&self) -> Option<(usize, usize)> {
        matches!(self.vi_mode()?, Mode::Visual | Mode::VisualLine).then(|| self.vi_selection()).map(|(a, b, _)| (a, b))
    }

    /// `operator` on `a..b`; `lines`: whole lines, without the last line break.
    fn vi_apply(&mut self, operator: ViAction, a: usize, b: usize, lines: bool) {
        let taken: String = self.text[a..b].iter().collect();
        self.clipboard = Some(if lines { format!("{taken}\n") } else { taken.clone() });
        let Some(vi) = &mut self.vi else { return };
        vi.register = (taken, lines);
        vi.mode = if operator == ViAction::Change { Mode::Insert } else { Mode::Normal };
        match operator {
            ViAction::Yank => self.cursor = a,
            ViAction::Delete if lines => {
                // With its line break: the one after, else the one before
                let (from, to) = if b < self.text.len() { (a, b + 1) } else { (a.saturating_sub(1), b) };
                self.replace(from, to, "", from, Change::Other);
                self.cursor = line_start(&self.text, self.cursor);
            }
            _ => if a < b { self.replace(a, b, "", a, Change::Other) },
        }
        self.vi_settle();
    }

    fn vi_insert(&mut self, action: ViAction) {
        let (start, end) = (line_start(&self.text, self.cursor), line_end(&self.text, self.cursor));
        match action {
            ViAction::InsertLineStart => self.cursor = self.vi_first_non_blank(start),
            ViAction::Append => self.cursor = (self.cursor + 1).min(end),
            ViAction::AppendLineEnd => self.cursor = end,
            ViAction::OpenBelow => self.replace(end, end, "\n", end + 1, Change::Other),
            ViAction::OpenAbove => self.replace(start, start, "\n", start, Change::Other),
            _ => {}
        }
        if let Some(vi) = &mut self.vi { vi.mode = Mode::Insert; }
        self.mark = None;
        self.last = None;
    }

    fn vi_paste(&mut self, after: bool, count: usize) {
        let Some((text, lines)) = self.vi.as_ref().map(|v| v.register.clone()) else { return };
        if text.is_empty() && !lines { return; }
        let (start, end) = (line_start(&self.text, self.cursor), line_end(&self.text, self.cursor));
        if lines {
            let block = vec![text; count].join("\n");
            let (at, with, cursor) = if after { (end, format!("\n{block}"), end + 1) } else { (start, format!("{block}\n"), start) };
            return self.replace(at, at, &with, cursor, Change::Other);
        }
        let with = text.repeat(count);
        let at = if after { (self.cursor + 1).min(end) } else { self.cursor };
        self.replace(at, at, &with, at + with.chars().count() - 1, Change::Other);
    }

    /// The line below joined to this one, with a space between them.
    fn vi_join(&mut self) {
        let end = line_end(&self.text, self.cursor);
        if end >= self.text.len() { return; }
        let next = self.vi_first_non_blank(end + 1);
        let blank = next >= self.text.len() || self.text[next] == '\n' || end == line_start(&self.text, end);
        self.replace(end, next, if blank { "" } else { " " }, end, Change::Other);
    }

    /// The last search again, forward or not.
    fn vi_find_again(&mut self, forward: bool) {
        if self.last_query.is_empty() { return; }
        let c = self.cursor;
        self.search = Some(Search { query: self.last_query.clone(), origin: c, forward, current: None, wrapped: false });
        self.locate(if forward { c + 1 } else { c }, true);
        if let Some((a, _)) = self.search.as_ref().and_then(|s| s.current) { self.cursor = a; }
        self.end_search(true);
    }

    fn vi_first_non_blank(&self, start: usize) -> usize {
        (start..line_end(&self.text, start)).find(|&i| !self.text[i].is_whitespace()).unwrap_or(line_end(&self.text, start))
    }

    /// Where `action` takes the cursor (`count` as typed), and what an operator covers.
    fn vi_motion(&mut self, action: ViAction, count: Option<usize>) -> Option<(usize, Reach)> {
        use ViAction::*;
        let n = count.unwrap_or(1);
        let c = self.cursor;
        let (start, end) = (line_start(&self.text, c), line_end(&self.text, c));
        let repeat = |f: &dyn Fn(usize) -> usize| (0..n).fold(c, |p, _| f(p));
        Some(match action {
            Left => (c.saturating_sub(n).max(start), Reach::Exclusive),
            Right => ((c + n).min(end), Reach::Exclusive),
            Down | Up => {
                let line = self.line_col().0;
                let last = self.text.iter().filter(|&&c| c == '\n').count();
                if line == if action == Down { last } else { 0 } { return None; }
                (self.vertical(if action == Down { n as isize } else { -(n as isize) }), Reach::Lines)
            }
            WordForward => (repeat(&|p| word_forward(&self.text, p)), Reach::Exclusive),
            WordBackward => (repeat(&|p| word_backward(&self.text, p)), Reach::Exclusive),
            WordEnd => (repeat(&|p| word_end(&self.text, p)), Reach::Inclusive),
            LineStart => (start, Reach::Exclusive),
            FirstNonBlank => (self.vi_first_non_blank(start), Reach::Exclusive),
            LineEnd => (end, Reach::Exclusive),
            BufferStart => (self.vi_first_non_blank(edit::nth_line_start(&self.text, n - 1)), Reach::Lines),
            BufferEnd => {
                let line = count.map_or(line_start(&self.text, self.text.len()), |n| edit::nth_line_start(&self.text, n - 1));
                (self.vi_first_non_blank(line), Reach::Lines)
            }
            ParagraphForward => (repeat(&|p| paragraph(&self.text, p, true)), Reach::Exclusive),
            ParagraphBackward => (repeat(&|p| paragraph(&self.text, p, false)), Reach::Exclusive),
            _ => return None,
        })
    }

    /// In normal mode the cursor is on a character, not past the end of its line.
    fn vi_settle(&mut self) {
        self.cursor = self.cursor.min(self.text.len());
        let start = line_start(&self.text, self.cursor);
        if self.vi_mode() == Some(Mode::Normal) && self.cursor > start && self.cursor == line_end(&self.text, start) { self.cursor -= 1; }
    }
}

/// Vi's classes of characters: blanks, words, punctuation.
fn class(c: char) -> u8 {
    if c.is_whitespace() { 0 } else if c.is_alphanumeric() || c == '_' { 1 } else { 2 }
}

fn word_forward(t: &[char], p: usize) -> usize {
    let Some(&c) = t.get(p) else { return p };
    let after = if class(c) == 0 { p } else { (p..t.len()).find(|&i| class(t[i]) != class(c)).unwrap_or(t.len()) };
    // An empty line is a word
    (after..t.len()).find(|&i| class(t[i]) != 0 || (i > p && t[i] == '\n' && t[i - 1] == '\n')).unwrap_or(t.len())
}

fn word_backward(t: &[char], p: usize) -> usize {
    let Some(end) = (0..p).rev().find(|&i| class(t[i]) != 0) else { return 0 };
    (0..end).rev().find(|&i| class(t[i]) != class(t[end])).map_or(0, |i| i + 1)
}

fn word_end(t: &[char], p: usize) -> usize {
    let Some(start) = (p + 1..t.len()).find(|&i| class(t[i]) != 0) else { return t.len().saturating_sub(1) };
    (start..t.len()).find(|&i| class(t[i]) != class(t[start])).unwrap_or(t.len()) - 1
}

/// The blank line after (before) the paragraph of `p`, else the end of the text.
fn paragraph(t: &[char], p: usize, forward: bool) -> usize {
    let blank = |i: usize| t[i] == '\n' && (i == 0 || t[i - 1] == '\n');
    if forward {
        let from = (p..t.len()).find(|&i| !blank(i)).unwrap_or(t.len());
        (from..t.len()).find(|&i| blank(i)).unwrap_or(t.len())
    } else {
        let from = (0..p).rev().find(|&i| !blank(i)).unwrap_or(0);
        (0..from).rev().find(|&i| blank(i)).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests;
