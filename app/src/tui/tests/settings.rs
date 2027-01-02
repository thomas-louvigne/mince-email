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
    // The password comes right after the address
    b.write("wrong");
    b.sees(&["•••••"]);
    // Leaving the password tries the connection by itself
    b.press("Enter");
    b.sees(&["✗ IMAP  The server refused"]);
    for _ in 0..10 { b.press("Enter"); }
    // Refused: the form is still there, filled
    assert!(b.app.status.1);
    b.sees(&["imap.x.org"]);
    for _ in 0..20 { b.press("Up"); }
    b.press("Down");
    for _ in 0..5 { b.press("Backspace"); }
    b.write("secret");
    b.press("Enter");
    b.sees(&["✓ IMAP  The connection works.", "✓ SMTP"]);
    for _ in 0..10 { b.press("Enter"); }
    assert_eq!(b.app.engine.accounts().len(), 1);
    // Told in green: the account is ready
    b.sees(&["✓ Account me@x.org ready: the connection works. Its mails are on their way."]);
    let at = b.place("Account me@x.org ready");
    assert_eq!(b.terminal.backend().buffer()[at].fg, ratatui::style::Color::Green);
    // Changed, it only says so
    b.app.open_settings();
    b.press("Enter");
    for _ in 0..20 { b.press("Enter"); if !b.app.status.0.is_empty() && b.app.status.0.contains("Changes saved") { break; } }
    b.sees(&["✓ Changes saved for me@x.org."]);
    assert!(!b.screen().contains("the connection works"));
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
    // A second one beside it, then taken away
    b.press("a");
    b.press("F4");
    b.press("Enter");
    assert_eq!(b.app.kb.of("compose"), ["F7", "F4"]);
    b.sees(&["F7, F4"]);
    b.press("Delete");
    assert_eq!(b.app.kb.of("compose"), ["F7"]);
    // One already taken is refused
    b.app.bind(Place::App, "search", 0, "F7");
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
    assert!(!b.screen().contains("Inbox (2)"));
}

#[test]
fn a_profile_chosen_and_a_file_to_edit() {
    let mut b = bench();
    to(&mut b, 2, "Keyboard profile");
    b.sees(&["Classic"]);
    b.press("Enter");
    assert_eq!(b.app.settings.keybindings, "emacs");
    b.press("e");
    b.sees(&["custom.yaml", "base: emacs"]);
    // Nothing changed: closed with its tab, back to the settings
    b.app.close_tab();
    assert!(b.app.compose.is_none() && b.app.in_settings());
}

#[test]
fn the_settings_changed_as_text_in_a_tab() {
    let mut b = bench();
    to(&mut b, 1, "Language");
    b.press("e");
    b.sees(&["settings.yaml", "keybindings: classic"]);
    let at = b.place("keybindings: classic");
    assert_eq!(b.terminal.backend().buffer()[at].fg, ratatui::style::Color::Cyan);
    let put = |b: &mut Bench, text: &str| { let e = &mut b.app.compose.as_mut().unwrap().editor; let all = e.text().len(); e.put(0, all, text); };
    // One that can't be read is not written, and stays open unless given up
    put(&mut b, "beside: [");
    b.app.close_tab();
    assert!(b.app.status.1 && b.app.compose.is_some() && b.app.settings.beside);
    b.press("n");
    assert!(b.app.compose.is_some());
    put(&mut b, "language: en\nbeside: false");
    b.press("ctrl+s");
    assert!(!b.app.settings.beside && b.app.compose.is_some());
    b.sees(&["settings.yaml saved."]);
    // A mail can't be sent from there
    b.press("ctrl+Enter");
    assert!(b.app.compose.is_some());
    put(&mut b, "beside: [");
    b.app.new_mail();
    assert!(b.app.editing_file());
    b.press("y");
    assert!(b.app.compose.is_none() && b.app.in_settings() && !b.app.settings.beside);
    b.press("e");
    b.app.new_mail();
    assert!(b.app.compose.is_some() && !b.app.editing_file() && b.app.tabs.at() == 0);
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
    b.press("s");
    b.write("me@old.org");
    b.press("Enter");
    b.write("secret");
    b.keys(&["Enter"; 11]);
    b.sees(&["Its mails arrive in", "work"]);
    b.press("Enter");
    assert_eq!(b.app.engine.accounts()[1].inbox_of, "work");
    b.sees(&["ready: the connection works. Mails can now leave from me@old.org."]);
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

#[test]
fn signatures_made_then_chosen() {
    let mut b = bench();
    b.press("ctrl+n");
    b.app.compose_action(mince_core::keybindings::ComposeAction::ChooseSignature);
    b.sees(&["No signature: add one"]);
    b.app.put_away();
    b.app.open_settings();
    b.keys(&["shift+Tab", "shift+Tab"]);
    for (name, text) in [("Me", "Ann\\nLyon"), ("Work", "ACME")] {
        b.press("a");
        b.write(name);
        b.press("Enter");
        b.write(text);
        b.press("Enter");
    }
    b.sees(&["Signature saved.", "By default · Ann", "ACME"]);
    b.press("a");
    b.write("Work");
    b.press("Enter");
    b.write("x");
    b.press("Enter");
    assert!(b.app.status.1);
    b.press("Escape");
    b.press("Escape");
    b.press("ctrl+n");
    let text = |b: &Bench| b.app.compose.as_ref().unwrap().editor.text();
    assert_eq!(text(&b), "\n\n-- \nAnn\nLyon\n");
    b.run("Choose the signature");
    b.sees(&["✓ Me", "No signature"]);
    b.write("Work");
    b.press("Enter");
    assert_eq!(text(&b), "\n\n-- \nACME\n");
    b.app.put_away();
    // Another one by default, then deleted
    b.app.open_settings();
    b.keys(&["shift+Tab", "shift+Tab"]);
    b.press("Down");
    b.press("space");
    assert_eq!(b.app.settings.signature, "Work.txt");
    b.press("Delete");
    b.sees(&["Delete the signature “Work”?"]);
    b.press("y");
    assert!(b.app.settings.signature.is_empty() && b.app.engine.signatures().len() == 1);
}

#[test]
fn connections_tried_before_saving() {
    let mut b = bench();
    b.app.open_settings();
    b.press("Enter");
    b.press("Down");
    b.write("wrong");
    b.sees(&["•••••", "F3: test"]);
    b.press("F2");
    b.sees(&["wrong"]);
    b.press("F3");
    b.sees(&["✗ IMAP  The server refused", "✗ SMTP"]);
    for _ in 0..5 { b.press("Backspace"); }
    assert!(!b.screen().contains("IMAP  "));
    // The password known is used when none is typed
    b.press("F3");
    b.sees(&["✓ IMAP  The connection works.", "✓ SMTP"]);
    b.press("Escape");
    b.press("Down");
    b.press("Enter");
    assert!(!b.screen().contains("✓ IMAP"));
    b.write("http://dav.org");
    b.press("F3");
    b.sees(&["✗ CardDAV"]);
}

#[test]
fn contacts_not_connected_are_offered() {
    let mut b = bench();
    b.app.open_settings();
    b.sees(&["Not connected · Enter to connect"]);
    b.press("Down");
    b.press("Enter");
    b.sees(&["Server of the contacts"]);
}

#[test]
fn the_phrases_of_an_empty_inbox_changed() {
    let mut b = bench();
    to(&mut b, 1, "empty inbox");
    b.press("Enter");
    b.sees(&["inbox.txt", "Empty inbox."]);
    let e = &mut b.app.compose.as_mut().unwrap().editor;
    let all = e.text().chars().count();
    e.put(0, all, "Go home.\n");
    b.press("ctrl+s");
    b.app.close_tab();
    assert_eq!(b.app.phrases.inbox, ["Go home."]);
    b.app.close_tab();
    b.app.mails.clear();
    b.app.rows.clear();
    b.sees(&["Go home."]);
}
