//! The signatures: files of the synced folder, one of them put under each new mail, and
//! changed for another in the mail being written.

use crate::editor::Editor;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    /// Its file in `signatures/`.
    pub file: String,
    pub text: String,
}

impl Signature {
    /// Its name: that of its file, without what tells its kind.
    pub fn label(&self) -> &str { self.file.rsplit_once('.').map_or(&self.file, |(name, _)| name) }
}

/// As it is in a mail, under the line that mail programs know.
pub fn block(text: &str) -> String { format!("-- \n{}", text.trim_end()) }

/// Where the signature `text` starts in `body`: at its end, else the first one there.
fn place(body: &str, text: &str) -> Option<usize> {
    if text.trim().is_empty() { return None; }
    let block = block(text);
    let alone = |i: usize| (i == 0 || body[..i].ends_with('\n')) && (body[i + block.len()..].is_empty() || body[i + block.len()..].starts_with('\n'));
    let last = body.trim_end().strip_suffix(block.as_str()).map(str::len).filter(|&i| alone(i));
    last.or_else(|| body.match_indices(&block).map(|(i, _)| i).find(|&i| alone(i)))
}

/// The one of `all` that `body` has.
// shortcut: told by its text, so one changed by hand in the mail is no longer known, and another is added; to keep its place if that is done often
pub fn current<'a>(body: &str, all: &'a [Signature]) -> Option<&'a Signature> { all.iter().filter(|s| place(body, &s.text).is_some()).max_by_key(|s| s.text.len()) }

/// The signature of the mail in `e` changed for `new`, or taken away; the cursor stays in the text.
pub fn change(e: &mut Editor, all: &[Signature], new: Option<&str>) {
    let body = e.text();
    let new = new.filter(|t| !t.trim().is_empty());
    let found = current(&body, all).and_then(|s| place(&body, &s.text).map(|at| (at, at + block(&s.text).len())));
    let newlines = |before: &str| before.chars().rev().take_while(|c| *c == '\n').count().min(2);
    let (from, to, with) = match (found, new) {
        (Some((from, to)), Some(t)) => (from, to, block(t)),
        (Some((from, to)), None) => (from - newlines(&body[..from]), to, String::new()),
        (None, Some(t)) => (body.len(), body.len(), format!("{}{}\n", "\n".repeat(2 - newlines(&body)), block(t))),
        (None, None) => return,
    };
    let (from, to, cursor) = (body[..from].chars().count(), body[..to].chars().count(), e.cursor);
    e.put(from, to, &with);
    e.cursor = if cursor >= to && to > from { cursor - to + from + with.chars().count() } else { cursor.min(from) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    fn all() -> Vec<Signature> { [("Me.txt", "Ann\n"), ("Work.md", "Ann\nACME é"), ("empty.txt", "")].map(|(f, t)| Signature { file: f.into(), text: t.into() }).to_vec() }

    /// `body` with the cursor at `cursor`, then with `new`.
    fn changed(body: &str, cursor: usize, new: Option<&str>) -> (String, usize) {
        let mut e = Editor::new(Format::Markdown, body);
        e.cursor = cursor;
        change(&mut e, &all(), new);
        (e.text(), e.cursor)
    }

    #[test]
    fn one_for_another() {
        let mail = "Hé\n\n-- \nAnn\nACME é\n";
        assert_eq!(current(mail, &all()).unwrap().label(), "Work");
        assert_eq!(changed(mail, 2, Some("Ann")), ("Hé\n\n-- \nAnn\n".into(), 2));
        assert_eq!(changed(mail, 2, None), ("Hé\n".into(), 2));
        // The cursor in it goes before it
        assert_eq!(changed(mail, 12, None).1, 2);
        assert_eq!(changed("Hé", 1, Some("Ann")), ("Hé\n\n-- \nAnn\n".into(), 1));
        assert_eq!(changed("", 0, Some("Ann")), ("\n\n-- \nAnn\n".into(), 0));
        assert_eq!(changed("Hé", 1, None), ("Hé".into(), 1));
    }

    #[test]
    fn that_of_the_mail_not_of_the_one_quoted() {
        // An answer: under what it quotes
        assert_eq!(changed("\n\n-- \nAnn\n\nBob\n\n-- \nAnn\n", 0, Some("X")).0, "\n\n-- \nAnn\n\nBob\n\n-- \nX\n");
        // A mail sent on: over it
        assert_eq!(changed("a\n-- \nAnn\n\nBob said\n-- \nAnn\nend", 0, Some("X")).0, "a\n-- \nX\n\nBob said\n-- \nAnn\nend");
        for none in ["> -- \n> Ann", "-- \nAnna", "x-- \nAnn", "Ann"] { assert_eq!(current(none, &all()), None, "{none}"); }
    }

    #[test]
    fn undone_at_once() {
        let mut e = Editor::new(Format::Markdown, "Hi\n\n-- \nAnn\n");
        change(&mut e, &all(), None);
        e.action("undo", 10);
        assert_eq!(e.text(), "Hi\n\n-- \nAnn\n");
    }
}
