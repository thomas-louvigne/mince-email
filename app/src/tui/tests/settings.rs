//! The settings changed from the terminal.

use super::*;
use mince_core::keybindings::Place;

/// To the line of the settings whose name holds `name`.
fn to(b: &mut Bench, tabs: usize, name: &str) {
    use crate::tui::settings::Tab;
    // From the first tab
    if b.app.in_settings() { b.app.close_tab(); }
    b.app.open_settings();
    for _ in 0..tabs { b.press("Tab"); }
    let at = b.app.panel_lines(Tab::ALL[tabs]).iter().position(|(n, _)| n.contains(name)).unwrap();
    for _ in 0..at { b.press("Down"); }
}

#[test]
fn an_account_added_then_removed() {
    let mut b = empty(|_| ());
    b.sees(&["No account yet"]);
    b.app.open_settings();
    b.press("a");
    b.write("me@x.org");
    b.press("Enter");
    // The servers are guessed
    b.sees(&["imap.x.org", "993", "smtp.x.org"]);
    for _ in 0..3 { b.press("Enter"); }
    b.write("wrong");
    b.sees(&["•••••"]);
    for _ in 0..8 { b.press("Enter"); }
    // Refused: the form is still there, filled
    assert!(b.app.status.1);
    b.sees(&["imap.x.org"]);
    for _ in 0..20 { b.press("Up"); }
    for _ in 0..4 { b.press("Down"); }
    for _ in 0..5 { b.press("Backspace"); }
    b.write("secret");
    for _ in 0..8 { b.press("Enter"); }
    assert_eq!(b.app.engine.accounts().len(), 1);
    b.sees(&["Account me@x.org added"]);
    b.app.open_settings();
    b.press("Delete");
    b.sees(&["stay on the server"]);
    b.press("y");
    assert!(b.app.engine.accounts().is_empty());
}

#[test]
fn options_changed_and_kept() {
    let mut b = bench();
    to(&mut b, 1, "Send mails as HTML");
    b.press("Enter");
    assert!(!b.app.engine.files.settings().0.send_html);
    to(&mut b, 1, "Days of mails");
    b.press("Enter");
    b.keys(&["Backspace", "Backspace"]);
    b.write("7");
    b.press("Enter");
    assert_eq!(b.app.settings.recent_days, 7);
    to(&mut b, 1, "Language");
    b.press("Enter");
    b.press("Escape");
    b.sees(&["Brouillons"]);
}

#[test]
fn shortcuts_changed_in_a_profile_of_the_users() {
    let mut b = bench();
    to(&mut b, 2, "New mail");
    b.press("Enter");
    b.press("F7");
    b.press("Enter");
    assert_eq!((b.app.settings.keybindings.as_str(), b.app.kb.of("compose").to_vec()), ("custom", vec!["F7".to_string()]));
    assert!(b.dir.path().join("config/keybindings/custom.yaml").exists());
    // One already taken is refused
    b.app.bind(Place::App, "search", vec!["F7".into()]);
    assert!(b.app.status.1 && b.app.status.0.contains("New mail"));
    b.press("Escape");
    b.press("F7");
    assert!(b.app.compose.is_some());
}

#[test]
fn frames_moved_and_hidden() {
    let mut b = bench();
    to(&mut b, 3, "Folders");
    b.press("Right");
    b.press("space");
    let layout = b.app.engine.settings().layout;
    assert!(layout.hidden.contains(&mince_core::Frame::Folders));
    assert!(!layout.column(mince_core::layout::Column::Left).contains(&mince_core::Frame::Folders));
    b.press("Escape");
    assert!(!b.screen().contains("INBOX (2)"));
}

#[test]
fn a_profile_chosen_and_a_file_to_edit() {
    let mut b = bench();
    to(&mut b, 2, "Keyboard profile");
    b.sees(&["Classic"]);
    b.press("Enter");
    assert_eq!(b.app.settings.keybindings, "emacs");
    b.press("e");
    let path = b.app.to_edit.take().unwrap();
    assert!(path.ends_with("keybindings/custom.yaml") && path.exists());
    std::fs::write(b.dir.path().join("config/settings.yaml"), "language: en\nbeside: false").unwrap();
    b.app.edited(Ok(()));
    assert!(!b.app.settings.beside);
    b.app.edited(Err(std::io::Error::other("vim")));
    assert!(b.app.status.1);
}

#[test]
fn without_an_account_little_can_be_done() {
    let mut b = empty(|_| ());
    b.press("F5");
    assert!(b.app.status.1 && b.app.compose.is_none());
}

#[test]
fn an_address_redirected_sends_too() {
    let mut b = bench();
    b.app.open_settings();
    b.press("a");
    b.write("me@old.org");
    b.keys(&["Enter"; 4]);
    b.write("secret");
    b.keys(&["Enter"; 8]);
    b.sees(&["Its mails arrive in", "its own inbox"]);
    b.press("space");
    b.press("Enter");
    assert_eq!(b.app.engine.accounts()[1].inbox_of, "work");
    b.sees(&["Account saved"]);
    b.app.open_settings();
    b.sees(&["me@old.org → work"]);
    b.app.close_tab();
    // It has no folders of its own, but mails leave from it
    assert!(!b.screen().contains("◉ me@old.org"));
    b.press("ctrl+n");
    b.press("ctrl+shift+e");
    b.sees(&["From: me@old.org"]);
    b.write("ann@x.org");
    b.press("ctrl+Enter");
    assert!(String::from_utf8_lossy(&b.fake.world().sent[0]).contains("From: me@old.org"));
    b.press("ctrl+n");
    b.keys(&["ctrl+shift+e"; 2]);
    assert_eq!(b.app.compose.as_ref().unwrap().draft.account, "work");
}
