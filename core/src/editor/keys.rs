//! The keys of the editor that are no shortcut, as the terminal and the window
//! give them: `token` is the key as the shortcuts write it, `typed` the
//! character it types.

use super::{Editor, Mode};
use crate::keybindings::Keybindings;

impl Editor {
    /// Vi's normal or visual mode has the keys.
    pub fn commands(&self) -> bool { self.vi_mode().is_some_and(|m| m != Mode::Insert) }

    /// A key the editor waits for: in a search, the character to cut up to, a
    /// count of vi. `pending`: a shortcut of several keys is begun. False when
    /// the key is not for it.
    pub fn waits(&mut self, token: &str, typed: Option<char>, kb: &Keybindings, pending: bool) -> bool {
        if self.zap {
            match typed { Some(c) => self.zap_to(c), None => self.zap = false }
            return true;
        }
        if self.search.is_some() {
            match (token, typed) {
                ("Enter", _) => self.end_search(true),
                ("Escape", _) => self.end_search(false),
                ("Backspace", _) => self.search_edit(None),
                (_, Some(c)) => self.search_edit(Some(c)),
                // The shortcuts of the search go on with it; another one ends it
                _ => match ["find", "find_previous"].into_iter().find(|id| kb.of(id).iter().any(|k| k == token)) {
                    Some(id) => self.find(id == "find"),
                    None => { self.end_search(true); return false; }
                },
            }
            return true;
        }
        if self.vi.is_none() || pending { return false; }
        if token == "Escape" { self.vi_escape(); return true; }
        self.commands() && typed.is_some_and(|d| self.vi_digit(d))
    }

    /// What a key usually does; `page`: the lines in view. False when nothing.
    pub fn plain_key(&mut self, token: &str, typed: Option<char>, page: usize) -> bool {
        if self.commands() { return false; }
        let (shift, name) = token.strip_prefix("shift+").map_or((false, token), |n| (true, n));
        let motion = match name {
            "ArrowLeft" => Some("backward_char"),
            "ArrowRight" => Some("forward_char"),
            "ArrowUp" => Some("previous_line"),
            "ArrowDown" => Some("next_line"),
            "Home" => Some("beginning_of_line"),
            "End" => Some("end_of_line"),
            "PageUp" => Some("scroll_up"),
            "PageDown" => Some("scroll_down"),
            _ => None,
        };
        if let Some(id) = motion {
            // Shift selects; with Emacs' mark, the region follows the cursor anyway
            if !self.prefs.emacs_mark { self.mark = if shift { self.mark.or(Some(self.cursor)) } else { None }; }
            return self.action(id, page);
        }
        match (name, typed) {
            ("Enter", _) => self.enter(),
            ("Backspace", _) => self.backspace(),
            ("Delete", _) => self.delete(),
            ("Tab", _) if !shift => self.insert("    "),
            (_, Some(c)) => {
                // Typing replaces the selection, but where a bracket wraps it
                if c.is_alphanumeric() && !self.prefs.emacs_mark && self.region().is_some_and(|(a, b)| a < b) { self.backspace(); }
                self.type_char(c);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Vi;
    use crate::Format;

    fn editor(text: &str) -> Editor {
        let mut e = Editor::new(Format::Org, text);
        e.prefs.emacs_mark = false;
        e
    }

    #[test]
    fn usual_keys() {
        let mut e = editor("one two");
        for k in ["End", "shift+ArrowLeft", "shift+ArrowLeft", "shift+ArrowLeft"] { assert!(e.plain_key(k, None, 9)); }
        e.plain_key("x", Some('x'), 9);
        assert_eq!(e.text(), "one x");
        for k in ["Enter", "Tab", "Backspace", "Home", "Delete", "ArrowUp", "ArrowDown", "ArrowRight", "PageUp", "PageDown"] { assert!(e.plain_key(k, None, 9), "{k}"); }
        assert_eq!(e.text(), "one x\n  ");
        assert!(!e.plain_key("F3", None, 9) && !e.plain_key("shift+Tab", None, 9));
    }

    #[test]
    fn searching_takes_the_keys() {
        let kb = Keybindings::preset("classic");
        let find = kb.of("find")[0].clone();
        let mut e = editor("ab ab ab");
        assert!(!e.waits("a", Some('a'), &kb, false));
        e.find(true);
        for (k, c) in [("a", Some('a')), ("x", Some('x')), ("Backspace", None), (find.as_str(), None), ("Enter", None)] { assert!(e.waits(k, c, &kb, false), "{k}"); }
        assert!(e.search.is_none() && e.cursor > 0);
        e.find(true);
        assert!(e.waits("Escape", None, &kb, false) && e.search.is_none());
        e.find(true);
        assert!(!e.waits("ctrl+s", None, &kb, false) && e.search.is_none());
    }

    #[test]
    fn vi_and_zap_take_theirs() {
        let kb = Keybindings::preset("vi");
        let mut e = editor("a,b");
        e.zap = true;
        assert!(e.waits(",", Some(','), &kb, false) && !e.zap);
        e.zap = true;
        assert!(e.waits("F1", None, &kb, false) && !e.zap);
        e.vi = Some(Vi::default());
        assert!(e.waits("Escape", None, &kb, false) && e.commands());
        assert!(e.waits("3", Some('3'), &kb, false) && !e.waits("3", Some('3'), &kb, true) && !e.waits("x", Some('x'), &kb, false));
        assert!(!e.plain_key("x", Some('x'), 9));
    }
}
