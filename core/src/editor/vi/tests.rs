use super::*;
use crate::keybindings::{Chord, Keybindings, Place, Resolution};

fn ed(text: &str, at: usize) -> Editor {
    let mut e = Editor::new(Format::Org, text);
    e.vi = Some(Vi::default());
    e.cursor = at;
    e
}

/// `keys` typed as in a terminal: commands through the shortcuts of the vi
/// profile, text in insert mode, `⎋` for Escape.
fn keys(e: &mut Editor, keys: &str) {
    let kb = Keybindings::preset("vi");
    let mut chord = Chord::default();
    for c in keys.chars() {
        if c == '⎋' { e.vi_escape(); continue; }
        if e.vi_mode() == Some(Mode::Insert) { e.insert(&c.to_string()); continue; }
        if !chord.pending() && e.vi_digit(c) { continue; }
        let name = if c.is_uppercase() { format!("shift+{}", c.to_lowercase()) } else { c.to_string() };
        if let Resolution::Action(_, id) = chord.step(&kb, &[Place::Vi], &name) { e.vi_command(ViAction::from_id(&id).unwrap()); }
    }
}

/// The text after `typed` on `text`, from the char `at`, and the cursor.
fn after(text: &str, at: usize, typed: &str) -> (String, usize) {
    let mut e = ed(text, at);
    keys(&mut e, typed);
    (e.text(), e.cursor)
}

#[test]
fn moves() {
    let t = "un deux.trois\n\n  fin";
    for (typed, at) in [("w", 3), ("3w", 8), ("4w", 14), ("5w", 17), ("e", 1), ("2e", 6), ("$", 12), ("$0", 0), ("j", 14), ("2j", 15),
        ("G", 17), ("G^", 17), ("Ggg", 0), ("3gg", 17), ("3G", 17), ("}", 14), ("G{", 14), ("lll", 3), ("9l", 9), ("Gb", 8), ("99w", 19), ("k", 0), ("wh", 2)] {
        assert_eq!(after(t, 0, typed), (t.to_string(), at), "{typed}");
    }
}

#[test]
fn operators_on_motions() {
    for (text, at, typed, expected) in [
        ("un deux trois", 0, "dw", "deux trois"),
        ("un deux trois", 0, "2dw", "trois"),
        ("un deux trois", 0, "d2w", "trois"),
        ("un\ndeux", 0, "dw", "\ndeux"),
        ("un deux", 0, "de", " deux"),
        ("un deux", 3, "db", "deux"),
        ("un deux", 3, "d$", "un "),
        ("un deux", 3, "D", "un "),
        ("a\nb\nc\nd", 2, "dd", "a\nc\nd"),
        ("a\nb\nc\nd", 2, "2dd", "a\nd"),
        ("a\nb", 2, "dd", "a"),
        ("a\nb\nc", 0, "dj", "c"),
        ("a\nb\nc", 4, "dk", "a"),
        ("a", 0, "dj", "a"),
        ("a\nb\nc", 2, "dG", "a"),
        ("abc", 0, "2x", "c"),
        ("abc", 0, "dl", "bc"),
    ] {
        assert_eq!(after(text, at, typed).0, expected, "{text:?} {typed}");
    }
}

#[test]
fn changes_and_insertions() {
    for (text, at, typed, expected) in [
        ("un deux", 0, "cwXY⎋", "XY deux"),
        ("un deux", 3, "Cfin⎋", "un fin"),
        ("a\nb\nc", 2, "ccx⎋", "a\nx\nc"),
        ("bc", 0, "ia⎋", "abc"),
        ("ac", 0, "ab⎋", "abc"),
        ("  b", 2, "Ia⎋", "  ab"),
        ("ab", 0, "Ac⎋", "abc"),
        ("a\nc", 0, "ob⎋", "a\nb\nc"),
        ("a\nc", 2, "Ob⎋", "a\nb\nc"),
        ("a\n  b\n\nc", 0, "J", "a b\n\nc"),
        ("a\nb\nc", 0, "3J", "a b c"),
        ("a", 0, "J", "a"),
    ] {
        assert_eq!(after(text, at, typed).0, expected, "{text:?} {typed}");
    }
}

#[test]
fn yank_and_paste() {
    assert_eq!(after("ab", 0, "xp"), ("ba".into(), 1));
    assert_eq!(after("a\nb", 0, "yyp"), ("a\na\nb".into(), 2));
    assert_eq!(after("a\nb", 2, "yyP"), ("a\nb\nb".into(), 2));
    assert_eq!(after("a\nb", 0, "yy2p"), ("a\na\na\nb".into(), 2));
    assert_eq!(after("ab cd", 0, "yw$p"), ("ab cdab ".into(), 7));
    assert_eq!(after("ab", 0, "p"), ("ab".into(), 0));
    let mut e = ed("a\nb", 0);
    keys(&mut e, "yy");
    assert_eq!(e.clipboard.as_deref(), Some("a\n"));
}

#[test]
fn visual_mode() {
    assert_eq!(after("un deux", 0, "ved").0, " deux");
    assert_eq!(after("un deux", 0, "vex").0, " deux");
    assert_eq!(after("a\nb\nc", 0, "Vjd").0, "c");
    assert_eq!(after("un deux", 0, "vecX⎋").0, "X deux");
    let mut e = ed("a\nb\nc", 0);
    keys(&mut e, "vj");
    assert_eq!(e.vi_selected(), Some((0, 3)));
    keys(&mut e, "V");
    assert_eq!((e.vi_mode(), e.vi_selected()), (Some(Mode::VisualLine), Some((0, 3))));
    keys(&mut e, "V");
    assert_eq!((e.vi_mode(), e.vi_selected()), (Some(Mode::Normal), None));
}

#[test]
fn undo_redo_and_escape() {
    let mut e = ed("a\nb\nc", 0);
    keys(&mut e, "dddd");
    assert_eq!(e.text(), "c");
    keys(&mut e, "2u");
    assert_eq!(e.text(), "a\nb\nc");
    e.vi_command(ViAction::Redo);
    assert_eq!(e.text(), "b\nc");
    // An operator given up
    keys(&mut e, "d");
    assert!(e.vi_escape());
    assert!(!e.vi_escape());
    keys(&mut e, "j");
    assert_eq!(e.text(), "b\nc");
}

#[test]
fn searches_again() {
    let mut e = ed("mail x mail y mail", 0);
    keys(&mut e, "n/");
    for c in "mail".chars() { e.search_edit(Some(c)); }
    e.end_search(true);
    e.cursor = 0;
    keys(&mut e, "n");
    assert_eq!(e.cursor, 7);
    keys(&mut e, "nn");
    assert_eq!(e.cursor, 0);
    keys(&mut e, "N");
    assert_eq!(e.cursor, 14);
}

#[test]
fn nothing_without_the_profile() {
    let mut e = Editor::new(Format::Org, "ab");
    assert!(!e.vi_digit('2') && !e.vi_escape());
    e.vi_command(ViAction::DeleteChar);
    assert_eq!((e.text().as_str(), e.vi_mode(), e.vi_selected()), ("ab", None, None));
}
