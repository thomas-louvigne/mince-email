//! What the next key acts on, and what is told while mails are sorted.

use super::*;
use mince_core::account::Account;

/// The interface with `n` more mails in the inbox.
fn full(n: usize) -> Bench {
    let mut b = bench();
    for i in 0..n { b.fake.world().put("INBOX", message(&format!("<m{i}@x>"), &format!("Mail {i}"), "x")); }
    b.app.engine.sync_all();
    b.wait();
    b.app.focus = Focus::Mails;
    b.press("Home");
    b
}

fn subject(b: &Bench) -> String { b.app.selected().unwrap().subject.clone() }

#[test]
fn the_selection_seen_is_what_the_keys_act_on() {
    let mut b = full(2);
    b.keys(&["x", "x"]);
    let picked = b.app.picked.clone();
    // Another mail is read beside it
    b.press("Enter");
    assert!(b.app.focus == Focus::Reader && b.app.picked == picked);
    b.sees(&["2 selected"]);
    b.press("e");
    b.sees(&["2 mails archived."]);
    assert!(b.app.picked.is_empty() && b.app.mails.iter().all(|e| !picked.contains(&e.id)));
}

#[test]
fn a_selection_hidden_is_left_alone() {
    let mut b = full(2);
    b.keys(&["x", "x"]);
    b.press("F8");
    b.press("Enter");
    assert!(!b.app.areas.iter().any(|(_, f)| *f == Focus::Mails));
    let read = b.app.reading.as_ref().unwrap().mail.envelope.id.clone();
    b.press("e");
    assert_eq!(b.app.picked.len(), 2);
    assert!(b.app.mails.len() == 3 && b.app.mails.iter().all(|e| e.id != read));
}

#[test]
fn undone_the_cursor_is_back_on_the_mail() {
    let mut b = full(2);
    b.press("Down");
    let was = subject(&b);
    b.press("e");
    assert_ne!(subject(&b), was);
    b.press("ctrl+z");
    assert_eq!(subject(&b), was);
}

#[test]
fn a_page_of_the_list_at_a_time() {
    let mut b = full(60);
    b.press("PageDown");
    let page = b.app.row_at;
    assert!(page > 5 && page < 40, "{page}");
    b.press("PageUp");
    assert_eq!(b.app.row_at, 0);
}

#[test]
fn a_search_left_by_escape() {
    let mut b = full(2);
    b.press("Down");
    let (was, source) = (subject(&b), b.app.source.clone());
    b.press("/");
    b.write("zzz");
    b.press("Enter");
    b.sees(&["Search: zzz", "Nothing found for “zzz”"]);
    // Another one in its place: the first list is what comes back
    b.press("/");
    for _ in 0..3 { b.press("Backspace"); }
    b.write("noon");
    b.press("Enter");
    b.press("Escape");
    assert_eq!((subject(&b), &b.app.source), (was, &source));
}

#[test]
fn an_error_stays_while_the_cursor_moves() {
    let mut b = full(2);
    b.fake.world().down = true;
    b.app.engine.sync_all();
    b.wait();
    assert!(b.app.status.1);
    b.press("Down");
    b.sees(&["work · ", "work !"]);
    b.press("ctrl+a");
    assert!(b.app.status.0.is_empty());
    b.press("Escape");
    // The account keeps the sign until it answers
    b.sees(&["work !"]);
    b.fake.world().down = false;
    b.app.engine.sync_all();
    b.wait();
    assert!(!b.screen().contains("work !"));
    // So does what can be undone
    b.press("e");
    b.press("Down");
    b.sees(&["Ctrl+Z to undo"]);
    b.press("s");
    assert!(!b.screen().contains("Ctrl+Z to undo"));
}

#[test]
fn the_account_named_over_the_list_and_past_the_colours() {
    let mut b = bench();
    b.sees(&["Inbox "]);
    assert!(!b.screen().contains("Inbox · work"));
    for i in 0..6 { b.app.engine.save_account(None, Account { name: format!("more{i}"), ..Account::guess(&format!("me@y{i}.org")) }, "secret").unwrap(); }
    b.app.engine.sync_all();
    b.wait();
    b.app.refresh();
    b.sees(&["Inbox · work"]);
    b.app.show(Source::Inboxes);
    let screen = b.screen();
    let list: Vec<&str> = screen.lines().filter(|l| l.contains("Ann") && l.contains("work ")).collect();
    assert!(!list.is_empty(), "{screen}");
}
