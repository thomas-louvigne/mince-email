//! The terminal interface driven by its keys, over a mail server in memory.

use super::state::{App, Focus, Source};
use super::view;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use mince_backend::testing::{message, Fake, Memory, MIXED};
use mince_backend::{config::Paths, Engine};
use mince_core::account::Account;
use mince_core::Settings;
use ratatui::{backend::TestBackend, Terminal};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

mod acts;
mod attachments;
mod contacts;
mod rules;
mod settings;
mod sorting;
mod writing;

struct Bench { dir: tempfile::TempDir, fake: Fake, app: App, terminal: Terminal<TestBackend> }

/// The interface in English, an account `work`, a mail of Ann and one with attachments.
fn bench() -> Bench {
    let b = empty(|e| {
        e.save_account(None, Account { name: "work".into(), ..Account::guess("me@x.org") }, "secret").unwrap();
        e.sync_all();
    });
    assert!(!b.app.mails.is_empty());
    b
}

fn empty(prepare: impl FnOnce(&Engine)) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::new();
    fake.world().put("INBOX", message("<a@x>", "Lunch", "Noon?"));
    fake.world().put("INBOX", MIXED.to_vec());
    let at = |name: &str| dir.path().join(name);
    let (tx, events) = channel();
    let paths = Paths { config: at("config"), cache: at("cache"), folder: at("Mails"), downloads: at("Downloads") };
    let engine = Engine::new(paths, Box::new(Memory::default()), Box::new(fake.clone()), tx).unwrap();
    engine.set_settings(Settings { language: "en".into(), format: mince_core::Format::Org, undo_send_seconds: 0, ..Settings::default() }).unwrap();
    prepare(&engine);
    let mut b = Bench { dir, fake, app: App::new(engine, events), terminal: Terminal::new(TestBackend::new(140, 40)).unwrap() };
    b.app.listen();
    b.screen();
    b
}

impl Bench {
    fn screen(&mut self) -> String {
        self.terminal.draw(|f| view::draw(f, &mut self.app)).unwrap();
        self.terminal.backend().to_string()
    }

    /// A key written as a shortcut, `ctrl+n`; the background is waited for.
    fn press(&mut self, key: &str) {
        let mut parts: Vec<&str> = key.split('+').collect();
        let name = parts.pop().unwrap();
        let code = match name {
            "Enter" => KeyCode::Enter, "Escape" => KeyCode::Esc, "Tab" if parts.contains(&"shift") => KeyCode::BackTab, "Tab" => KeyCode::Tab,
            "Up" => KeyCode::Up, "Down" => KeyCode::Down, "Left" => KeyCode::Left, "Right" => KeyCode::Right, "Home" => KeyCode::Home, "End" => KeyCode::End,
            "Delete" => KeyCode::Delete, "Backspace" => KeyCode::Backspace, "PageDown" => KeyCode::PageDown, "PageUp" => KeyCode::PageUp,
            "space" => KeyCode::Char(' '), f if f.len() > 1 && f.starts_with('F') => KeyCode::F(f[1..].parse().unwrap()), c => KeyCode::Char(c.chars().next().unwrap()),
        };
        let modifiers = parts.iter().fold(KeyModifiers::NONE, |m, p| m | match *p { "ctrl" => KeyModifiers::CONTROL, "alt" => KeyModifiers::ALT, _ => KeyModifiers::SHIFT });
        self.app.key(KeyEvent::new(code, modifiers));
        self.wait();
    }

    fn keys(&mut self, keys: &[&str]) { for k in keys { self.press(k); } }

    fn write(&mut self, text: &str) { for c in text.chars() { self.app.key(KeyEvent::from(KeyCode::Char(c))); } }

    fn wait(&mut self) {
        let end = Instant::now() + Duration::from_secs(5);
        self.app.listen();
        while self.app.running > 0 { assert!(Instant::now() < end, "the background does not end"); std::thread::sleep(Duration::from_millis(2)); self.app.listen(); }
        self.screen();
    }

    /// An action run by its name in the list of the actions, as one would look for it.
    fn run(&mut self, label: &str) {
        self.app.list_commands();
        self.write(label);
        self.press("Enter");
    }

    fn sees(&mut self, texts: &[&str]) { let s = self.screen(); for t in texts { assert!(s.contains(t), "no {t:?} in\n{s}"); } }

    /// The cursor on the mail of this subject.
    fn on(&mut self, subject: &str) { self.app.focus = Focus::Mails; self.app.row_at = self.app.rows.iter().position(|r| self.app.mails[r.mail].subject == subject).unwrap(); }

    fn click(&mut self, text: &str) {
        let at = self.place(text);
        self.mouse_at(MouseEventKind::Down(MouseButton::Left), at);
        self.mouse_at(MouseEventKind::Up(MouseButton::Left), at);
    }

    /// The mouse on `text`.
    fn mouse(&mut self, kind: MouseEventKind, text: &str) {
        let at = self.place(text);
        self.mouse_at(kind, at);
    }

    /// The column and the line of `text`.
    fn place(&mut self, text: &str) -> (u16, u16) {
        let screen = self.screen();
        let (row, line) = screen.lines().enumerate().find(|(_, l)| l.contains(text)).unwrap();
        ((line.split(text).next().unwrap().chars().count() - 1) as u16, row as u16)
    }

    fn mouse_at(&mut self, kind: MouseEventKind, (column, row): (u16, u16)) {
        self.app.mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE });
        self.wait();
    }
}

#[test]
fn the_inbox_then_a_mail() {
    let mut b = bench();
    b.sees(&["Inbox (2)", "Lunch", "Ann", "Choose a mail", "Ctrl+Q Quit"]);
    b.on("Lunch");
    b.press("Enter");
    b.sees(&["Noon?", "From: Ann <ann@x.org>", "Inbox (1)"]);
    assert_eq!(b.app.focus, Focus::Reader);
    b.on("All");
    b.press("Enter");
    b.sees(&["Hello", "notes.txt (4"]);
    b.press("Escape");
    assert_eq!(b.app.focus, Focus::Mails);
}

#[test]
fn the_mail_beside_while_reading() {
    let mut b = bench();
    b.app.kb.tables.mail.insert("next_mail".into(), vec!["n".into(), "ArrowDown".into()]);
    b.app.kb.tables.mail.insert("previous_mail".into(), vec!["p".into(), "ArrowUp".into()]);
    let subjects: Vec<String> = b.app.rows.iter().map(|r| b.app.mails[r.mail].subject.clone()).collect();
    assert_eq!(subjects.len(), 2);
    b.app.row_at = 0;
    b.press("Enter");
    // The arrows stay on the mail; before the first and after the last, there is none
    for (key, at) in [("Down", 0), ("p", 0), ("n", 1), ("n", 1), ("Up", 1), ("p", 0)] {
        b.press(key);
        let read = &b.app.reading.as_ref().unwrap().mail.envelope;
        assert_eq!((&read.subject, b.app.row_at, b.app.focus), (&subjects[at], at, Focus::Reader), "{key}");
    }
}

#[test]
fn a_new_version_looked_for() {
    let mut b = bench();
    for (version, told) in [("99.0.0", "Version 99.0.0 is available"), ("0.0.1", "You have the latest version")] {
        b.fake.world().pages.insert(mince_core::update::MANIFEST.into(), format!("{{\"version\":\"{version}\"}}"));
        b.press("shift+F5");
        b.sees(&[told]);
    }
}

#[test]
fn a_mail_written_and_sent() {
    let mut b = bench();
    b.press("ctrl+n");
    b.write("ann@x.org");
    b.press("Enter");
    b.write("Hi");
    b.press("Enter");
    b.write("* Title");
    b.press("Enter");
    b.write("some text");
    b.sees(&["To: ann@x.org", "Subject: Hi", "* Title", "org · HTML"]);
    b.press("ctrl+Enter");
    b.sees(&["Mail sent."]);
    let sent = String::from_utf8(b.fake.world().sent[0].clone()).unwrap();
    assert!(sent.contains("Subject: Hi") && sent.contains("text/html") && sent.contains("some text"));
    assert!(b.app.compose.is_none() && b.app.engine.drafts().is_empty());
}

#[test]
fn a_mail_that_fails_to_leave_comes_back() {
    let mut b = bench();
    b.press("ctrl+n");
    b.press("ctrl+Enter");
    assert!(b.app.status.1 && b.app.compose.is_some());
    b.write("ann@x.org");
    b.fake.world().down = true;
    b.press("ctrl+Enter");
    assert!(b.app.status.1 && b.app.compose.is_some());
    assert_eq!(b.app.engine.drafts().len(), 1);
}

#[test]
fn drafts_kept_opened_and_deleted() {
    let mut b = bench();
    b.press("ctrl+n");
    b.write("bob@x.org");
    b.run("Close");
    assert!(b.app.compose.is_none());
    b.click("Drafts");
    b.sees(&["✎ bob@x.org"]);
    b.press("Enter");
    b.sees(&["To: bob@x.org"]);
    b.run("Close");
    b.app.focus = Focus::Mails;
    b.run("Delete");
    b.sees(&["Delete this draft?"]);
    b.keys(&["x", "y"]);
    assert!(b.app.drafts.is_empty());
}

#[test]
fn an_empty_mail_leaves_no_draft() {
    let mut b = bench();
    b.press("ctrl+n");
    b.run("Close");
    assert!(b.app.engine.drafts().is_empty());
}

#[test]
fn answers_and_forwards() {
    let mut b = bench();
    b.on("All");
    b.press("ctrl+shift+r");
    b.sees(&["To: Ann <ann@x.org>", "c@x.org", "Subject: Re: All", "Hello"]);
    b.run("Close");
    b.on("All");
    b.run("Forward");
    b.sees(&["Subject: Fwd: All", "Forwarded message", "⎘", "notes.txt"]);
}

#[test]
fn what_is_done_to_mails() {
    let mut b = bench();
    b.on("Lunch");
    b.run("Star");
    b.sees(&["★"]);
    b.on("Lunch");
    b.run("Archive");
    assert_eq!(b.app.mails.len(), 1);
    b.run("Move");
    b.sees(&["Move to", "Sent"]);
    b.write("tra");
    b.press("Enter");
    assert!(b.app.mails.is_empty());
    b.app.luck = 3;
    b.sees(&["All sorted"]);
    b.click("Trash");
    b.app.mail_action(mince_core::keybindings::MailAction::Delete);
    b.sees(&["for good?"]);
    b.press("n");
    assert_eq!(b.app.mails.len(), 1);
    b.app.mail_action(mince_core::keybindings::MailAction::Delete);
    b.press("y");
    assert!(b.app.mails.is_empty());
}

#[test]
fn searched_then_back() {
    let mut b = bench();
    b.app.app_action(mince_core::keybindings::AppAction::Search);
    b.write("noon");
    b.press("Enter");
    b.sees(&["Search: noon", "Lunch"]);
    assert_eq!(b.app.mails.len(), 1);
    b.app.app_action(mince_core::keybindings::AppAction::Close);
    assert!(matches!(b.app.source, Source::Folder { .. }));
}

#[test]
fn files_saved() {
    let mut b = bench();
    b.on("All");
    b.run("Save the attachments");
    b.press("Enter");
    assert_eq!(std::fs::read(b.dir.path().join("Downloads/notes.txt")).unwrap(), b"note");
    b.app.mail_action(mince_core::keybindings::MailAction::SaveAsFile);
    b.sees(&["Saved in"]);
    b.press("ctrl+n");
    b.app.attach(b.dir.path().join("Downloads/notes.txt").to_str().unwrap());
    b.sees(&["⎘"]);
    b.app.attach("/nowhere");
    assert!(b.app.status.1);
}

#[test]
fn the_text_edited_with_the_shortcuts() {
    let mut b = bench();
    b.press("ctrl+n");
    b.press("Escape");
    b.write("one two");
    b.keys(&["shift+Left", "shift+Left", "shift+Left", "ctrl+b"]);
    b.sees(&["one *two*"]);
    b.press("ctrl+z");
    b.sees(&["one two"]);
    b.run("Find");
    b.write("one");
    b.press("Enter");
    b.app.paste("a\r\nb");
    assert!(b.app.compose.as_ref().unwrap().editor.text().contains("a\nb"));
    b.app.toggle_format();
    b.app.toggle_html();
    b.sees(&["markdown · text"]);
}

#[test]
fn vi_has_its_modes() {
    let mut b = bench();
    let vi = Settings { keybindings: "vi".into(), ..b.app.settings.clone() };
    b.app.engine.set_settings(vi).unwrap();
    b.app.load_settings();
    b.app.new_mail();
    b.press("Escape");
    b.sees(&["NORMAL"]);
    b.write("ihello world");
    b.sees(&["INSERT", "hello world"]);
    b.press("Escape");
    b.write("0dw");
    assert_eq!(b.app.compose.as_ref().unwrap().editor.text().trim(), "world");
    b.write("vl");
    b.sees(&["VISUAL"]);
}

#[test]
fn every_part_reached_wide_or_narrow() {
    let mut b = bench();
    b.on("All");
    b.press("Enter");
    for _ in 0..8 { b.press("Tab"); }
    b.terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
    for focus in [Focus::Folders, Focus::Mails, Focus::Reader, Focus::Attachments] { b.app.focus = focus; b.screen(); assert_eq!(b.app.areas.len(), 1, "{focus:?}"); }
    b.terminal = Terminal::new(TestBackend::new(4, 2)).unwrap();
    b.app.new_mail();
    b.app.open_settings();
    b.screen();
}

#[test]
fn long_mails_scroll_and_hold_no_command() {
    let mut b = bench();
    b.fake.world().put("INBOX", message("<l@x>", "Long", &format!("top\u{1b}[2J\r\n{}\r\nbottom", "line\r\n\r\n".repeat(80))));
    b.app.engine.sync_all();
    b.wait();
    b.on("Long");
    b.press("Enter");
    let screen = b.screen();
    assert!(screen.contains("top") && !screen.contains('\u{1b}') && !screen.contains("bottom"));
    b.app.mail_action(mince_core::keybindings::MailAction::Last);
    b.sees(&["bottom"]);
}

#[test]
fn new_mails_and_failures_are_shown() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static TOLD: AtomicUsize = AtomicUsize::new(0);
    let mut b = bench();
    b.app.notify = |_, subject| { assert_eq!(subject, "Fresh"); TOLD.fetch_add(1, Ordering::Relaxed); };
    b.fake.world().put("INBOX", message("<f@x>", "Fresh", "x"));
    b.run("Synchronise");
    b.sees(&["Fresh"]);
    assert_eq!(TOLD.load(Ordering::Relaxed), 1);
    b.fake.world().down = true;
    b.run("Synchronise");
    assert!(b.app.status.1 && b.app.status.0.starts_with("work"));
}

#[test]
fn quitting_keeps_what_is_written() {
    let mut b = bench();
    b.press("ctrl+n");
    b.write("x");
    b.app.app_action(mince_core::keybindings::AppAction::Quit);
    assert!(b.app.quit);
    assert_eq!(b.app.engine.drafts().len(), 1);
}

#[test]
fn mails_and_settings_in_tabs() {
    let mut b = bench();
    b.on("Lunch");
    b.press("t");
    b.on("All");
    b.press("Enter");
    b.sees(&["Mails │ Lunch"]);
    b.press("ctrl+Tab");
    let screen = b.screen();
    assert!(screen.contains("Noon?") && !screen.contains("Inbox"));
    // What is written stays in its tab
    b.press("ctrl+r");
    b.write("kept");
    b.press("ctrl+shift+Tab");
    assert!(b.app.focus == Focus::Reader && !b.screen().contains("kept"));
    b.click("Lunch");
    b.sees(&["kept"]);
    b.press("ctrl+w");
    b.press("ctrl+w");
    assert!(!b.app.tabs.several() && b.app.reading.is_some() && b.app.compose.is_none());
    // The settings keep their place while a mail is read
    b.app.open_settings();
    b.keys(&["Tab", "Down", "ctrl+Tab"]);
    assert!(b.app.popup.is_none());
    b.press("ctrl+Tab");
    assert!(matches!(&b.app.popup, Some(crate::tui::popup::Popup::Settings(p)) if p.at == 1));
    b.press("Escape");
    assert!(!b.app.tabs.several());
    // A mail gone closes its tab
    b.on("Lunch");
    b.press("t");
    b.on("Lunch");
    b.run("Archive");
    assert!(!b.app.tabs.several());
}

#[test]
fn several_accounts_in_one_list() {
    let mut b = empty(|e| {
        for (name, email) in [("work", "me@x.org"), ("home", "me@y.org")] { e.save_account(None, Account { name: name.into(), ..Account::guess(email) }, "secret").unwrap(); }
        e.sync_all();
    });
    assert_eq!((b.app.source.clone(), b.app.mails.len()), (Source::Inboxes, 4));
    b.sees(&["All inboxes", "Starred", "◉ work", "◉ home", "●│", "│●"]);
    b.app.app_action(mince_core::keybindings::AppAction::NextAccount);
    assert!(matches!(&b.app.source, Source::Folder { account, .. } if account == "work"));
}

#[test]
fn two_columns_take_turns() {
    let mut b = bench();
    b.press("F8");
    assert!(!b.app.settings.beside);
    b.on("Lunch");
    b.press("Enter");
    assert!(b.screen().contains("Noon?") && !b.app.areas.iter().any(|(_, f)| *f == Focus::Mails));
    b.press("Escape");
    assert!(b.app.reading.is_none());
    b.sees(&["Lunch", "Inbox"]);
}

#[test]
fn in_two_columns_the_way_back_is_told() {
    let mut b = bench();
    b.press("Enter");
    assert!(!b.screen().contains("Back to the list"));
    b.press("F8");
    b.sees(&["Back to the list"]);
    b.press("Escape");
    assert!(b.app.reading.is_none() && !b.screen().contains("Back to the list"));
}
