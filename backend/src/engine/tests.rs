use super::*;
use mince_core::wire::Action;
use crate::testing::{message, Fake, Memory, MIXED};
use std::sync::mpsc::{channel, Receiver};

struct Bench { _dir: tempfile::TempDir, fake: Fake, engine: Arc<Engine>, events: Receiver<Event> }

/// An engine with an account `work`, its inbox holding a mail of Ann and one with attachments.
fn bench() -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::new();
    fake.world().put("INBOX", message("<a@x>", "Lunch", "Noon?"));
    fake.world().put("INBOX", MIXED.to_vec());
    let paths = Paths { config: dir.path().join("config"), cache: dir.path().join("cache"), folder: dir.path().join("Mails"), downloads: dir.path().join("Downloads") };
    let (tx, events) = channel();
    let engine = Engine::new(paths, Box::new(Memory::default()), Box::new(fake.clone()), tx).unwrap();
    engine.set_settings(Settings { undo_send_seconds: 0, ..Settings::default() }).unwrap();
    engine.save_account(None, account(), "secret").unwrap();
    engine.sync_all();
    Bench { _dir: dir, fake, engine, events }
}

fn account() -> Account { Account { name: "work".into(), ..Account::guess("me@x.org") } }

fn folder(account: &str, name: &str) -> Source { Source::Folder { account: account.into(), name: name.into() } }

fn inbox(b: &Bench) -> Vec<Envelope> { b.engine.mails(&folder("work", "INBOX")).unwrap() }

fn lunch(b: &Bench) -> MailId { inbox(b).into_iter().find(|e| e.subject == "Lunch").unwrap().id }

fn all(b: &Bench) -> MailId { inbox(b).into_iter().find(|e| e.subject == "All").unwrap().id }

mod acts;
mod attachments;
mod connection;
mod contacts;
mod phrases;
mod rules;
mod signatures;
mod conversations;
mod update;

const QUOTED: Quoted = Quoted { intro: "{from}:", date: "" };

#[test]
fn accounts_tried_before_they_are_saved() {
    let b = bench();
    let other = Account { name: "home".into(), ..account() };
    assert_eq!(b.engine.save_account(None, account(), "secret"), Err(Error::Config("account_name_taken")));
    assert!(matches!(b.engine.save_account(None, other.clone(), "wrong"), Err(Error::Login(_))));
    assert_eq!(b.engine.save_account(None, other.clone(), ""), Err(Error::NoPassword));
    assert_eq!(b.engine.accounts().len(), 1);
    // Renamed, the password kept: the mails are under the new name after the next synchronisation
    b.engine.save_account(Some("work"), other, "").unwrap();
    assert!(b.engine.folders().unwrap().is_empty());
    b.engine.sync_all();
    assert_eq!(b.engine.mails(&folder("home", "INBOX")).unwrap().len(), 2);
    assert_eq!(b.engine.files.accounts().unwrap()[0].name, "home");
    let text = std::fs::read_to_string(b.engine.paths.config.join("accounts.yaml")).unwrap();
    assert!(!text.contains("secret"));
    b.engine.remove_account("home").unwrap();
    assert!(b.engine.accounts().is_empty() && b.engine.folders().unwrap().is_empty());
}

#[test]
fn mails_opened() {
    let b = bench();
    let m = b.engine.open(&all(&b), false).unwrap();
    assert!(m.blocked_images && !b.engine.open(&all(&b), true).unwrap().blocked_images);
    assert_eq!(b.engine.open_as_text(&all(&b)).unwrap().0.text.trim(), "Hello");
    assert_eq!(b.engine.mails(&Source::Search("noon".into())).unwrap().len(), 1);
    assert_eq!(b.engine.open(&MailId::default(), false), Err(Error::NotFound));
}

#[test]
fn flags_follow_on_the_server() {
    let b = bench();
    let id = lunch(&b);
    b.engine.act(std::slice::from_ref(&id), &Action::Seen(true)).unwrap();
    b.engine.act(std::slice::from_ref(&id), &Action::Star(true)).unwrap();
    let flags = b.fake.world().folders["INBOX"][&id.uid].0;
    assert!(flags.seen && flags.starred);
    assert_eq!(b.engine.open(&id, false).unwrap().envelope.flags, flags);
    // Refused by the network: unchanged here too
    b.fake.world().down = true;
    assert!(b.engine.act(std::slice::from_ref(&id), &Action::Star(false)).is_err());
    assert!(b.engine.open(&id, false).unwrap().envelope.flags.starred);
}

#[test]
fn moved_archived_and_deleted() {
    let b = bench();
    b.engine.act(&[lunch(&b)], &Action::Archive).unwrap();
    let archived = b.engine.mails(&folder("work", "Archive")).unwrap().remove(0).id;
    b.engine.act(&[archived], &Action::Move("INBOX".into())).unwrap();
    b.engine.act(&[lunch(&b)], &Action::Move("INBOX".into())).unwrap();
    b.engine.act(&[lunch(&b)], &Action::Delete).unwrap();
    let trashed = b.engine.mails(&folder("work", "Trash")).unwrap().remove(0).id;
    assert_eq!(b.fake.world().folders["Trash"].len(), 1);
    b.engine.act(&[trashed], &Action::Delete).unwrap();
    assert!(b.fake.world().folders["Trash"].is_empty() && b.engine.mails(&folder("work", "Trash")).unwrap().is_empty());
}

#[test]
fn nothing_deleted_for_good_without_a_trash() {
    let b = bench();
    b.fake.world().folders.remove("Trash");
    b.fake.world().folders.remove("Archive");
    b.engine.sync_all();
    assert_eq!(b.engine.act(&[lunch(&b)], &Action::Delete), Err(Error::Config("error_no_trash")));
    assert_eq!(b.engine.act(&[lunch(&b)], &Action::Archive), Err(Error::Config("error_no_archive")));
    assert_eq!(b.fake.world().folders["INBOX"].len(), 2);
}

#[test]
fn an_answer_sent() {
    let b = bench();
    let mail = b.engine.open(&lunch(&b), false).unwrap();
    let mut draft = b.engine.reply(&mail, false, &QUOTED).unwrap();
    draft.body.insert_str(0, "Yes");
    let file = b.engine.save_draft(None, &draft).unwrap();
    assert_eq!(b.engine.drafts().len(), 1);
    b.engine.send(Some(&file), &draft).unwrap();
    assert!(b.engine.drafts().is_empty());
    let sent = b.engine.mails(&folder("work", "Sent")).unwrap();
    assert_eq!((sent.len(), sent[0].subject.as_str(), b.fake.world().sent.len()), (1, "Re: Lunch", 1));
    let answered = b.engine.open(&lunch(&b), false).unwrap().envelope;
    assert!(answered.flags.answered);
    assert_eq!(b.engine.conversation(&answered).unwrap().len(), 2);
    assert_eq!(std::fs::read_dir(b.engine.synced().0.join("sent")).unwrap().count(), 1);
}

/// An account of another address whose mails are redirected to `work`.
fn redirected() -> Account { Account { name: "old".into(), inbox_of: "work".into(), imap: Default::default(), ..Account::guess("me@old.org") } }

#[test]
fn sent_from_a_redirected_address() {
    let b = bench();
    b.engine.save_account(Some("work"), Account { server_keeps_sent: true, ..account() }, "").unwrap();
    assert!(matches!(b.engine.save_account(None, redirected(), "wrong"), Err(Error::Login(_))));
    b.engine.save_account(None, redirected(), "secret").unwrap();
    let raw = String::from_utf8(message("<r@x>", "Moved", "Hi")).unwrap().replace("To: me@x.org", "To: me@old.org, b@x.org");
    b.fake.world().put("INBOX", raw.into_bytes());
    b.events.try_iter().for_each(drop);
    b.engine.sync_all();
    // It has no inbox to look at
    assert!(!b.events.try_iter().any(|e| matches!(&e, Event::Syncing(a, _) | Event::Failed(a, _) if a == "old")));
    b.engine.watch("old");
    assert!(b.engine.watched.lock().unwrap().is_empty());
    let moved = inbox(&b).into_iter().find(|e| e.subject == "Moved").unwrap().id;
    let mail = b.engine.open(&moved, false).unwrap();
    let draft = b.engine.reply(&mail, true, &QUOTED).unwrap();
    assert_eq!((draft.account.as_str(), draft.cc.as_str()), ("old", "b@x.org"));
    assert_eq!(b.engine.forward(&mail, "").unwrap().account, "old");
    assert_eq!(b.engine.reply(&b.engine.open(&lunch(&b), false).unwrap(), false, &QUOTED).unwrap().account, "work");
    b.engine.send(None, &draft).unwrap();
    assert!(String::from_utf8_lossy(&b.fake.world().sent[0]).contains("From: me@old.org"));
    // The copy and the mark are where its mails arrive, whatever the server of that inbox keeps
    assert_eq!(b.engine.mails(&folder("work", "Sent")).unwrap().len(), 1);
    assert!(b.engine.open(&moved, false).unwrap().envelope.flags.answered);
}

#[test]
fn an_inbox_others_arrive_in() {
    let b = bench();
    b.engine.save_account(None, redirected(), "secret").unwrap();
    assert_eq!(b.engine.remove_account("work"), Err(Error::Config("account_inbox_used")));
    b.engine.save_account(Some("work"), Account { name: "home".into(), ..account() }, "").unwrap();
    assert_eq!(b.engine.files.accounts().unwrap()[1].inbox_of, "home");
    b.engine.remove_account("old").unwrap();
    b.engine.remove_account("home").unwrap();
    assert!(b.engine.accounts().is_empty());
}

#[test]
fn a_mail_not_sent_keeps_its_draft() {
    let b = bench();
    let mut draft = b.engine.new_draft("nope").unwrap();
    assert_eq!(draft.account, "work");
    let file = b.engine.save_draft(None, &draft).unwrap();
    assert!(matches!(b.engine.send(Some(&file), &draft), Err(Error::Draft(_))));
    draft.to = "ann@x.org".into();
    b.fake.world().down = true;
    assert!(matches!(b.engine.send(Some(&file), &draft), Err(Error::Network(_))));
    assert_eq!(b.engine.drafts().len(), 1);
}

#[test]
fn a_server_keeping_the_mails_sent_gets_no_copy() {
    let b = bench();
    b.engine.save_account(Some("work"), Account { server_keeps_sent: true, ..account() }, "").unwrap();
    let draft = Draft { to: "ann@x.org".into(), ..b.engine.new_draft("work").unwrap() };
    b.engine.send(None, &draft).unwrap();
    assert!(b.fake.world().folders["Sent"].is_empty());
}

#[test]
fn forwarded_with_its_attachments() {
    let b = bench();
    let draft = b.engine.forward(&b.engine.open(&all(&b), false).unwrap(), "From Ann").unwrap();
    assert_eq!(std::fs::read(&draft.attachments[0]).unwrap(), b"note");
    // The copies go with the draft, deleted or sent
    let there = |d: &Draft| std::path::Path::new(&d.attachments[0]).exists();
    let file = b.engine.save_draft(None, &draft).unwrap();
    assert!(there(&draft));
    b.engine.delete_draft(&file).unwrap();
    assert!(!there(&draft));
    let draft = Draft { to: "a@b.c".into(), ..b.engine.forward(&b.engine.open(&all(&b), false).unwrap(), "").unwrap() };
    let file = b.engine.save_draft(None, &draft).unwrap();
    b.engine.send(Some(&file), &draft).unwrap();
    assert!(!there(&draft) && b.engine.drafts().is_empty());
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(b.engine.save_attachments(&all(&b), Some(0), dir.path()).unwrap(), [dir.path().join("notes.txt")]);
    assert_eq!(b.engine.save_attachments(&all(&b), Some(9), dir.path()), Err(Error::NotFound));
    assert!(b.engine.keep(&all(&b), Format::Org).unwrap().exists());
}

#[test]
fn settings_kept_and_recent_files_written() {
    let b = bench();
    b.engine.set_settings(Settings { recent_days: 36_500, font_size: 1, ..Settings::default() }).unwrap();
    assert_eq!((b.engine.settings().font_size, b.engine.files.settings().0.recent_days), (8, 36_500));
    b.engine.update_recent().unwrap();
    assert!(std::fs::read_dir(b.engine.synced().0.join("recent")).unwrap().count() >= 1);
}

#[test]
fn no_account_no_mail() {
    let b = bench();
    b.engine.remove_account("work").unwrap();
    assert_eq!(b.engine.new_draft(""), Err(Error::Config("error_no_account")));
}

#[test]
fn new_mails_and_failures_are_told() {
    let b = bench();
    b.events.try_iter().for_each(drop);
    b.fake.world().put("INBOX", message("<n@x>", "News", "x"));
    b.engine.sync("work");
    let told: Vec<Event> = b.events.try_iter().collect();
    assert_eq!((told.first(), told.last()), (Some(&Event::Syncing("work".into(), true)), Some(&Event::Syncing("work".into(), false))));
    assert!(told.iter().any(|e| matches!(e, Event::New(m) if m.len() == 1 && m[0].subject == "News")));
    b.fake.world().down = true;
    b.engine.sync("work");
    assert!(b.events.try_iter().any(|e| matches!(e, Event::Failed(_, Error::Network(_)))));
}

#[test]
fn accounts_are_followed_in_the_background() {
    let b = bench();
    b.events.try_iter().for_each(drop);
    b.fake.world().put("INBOX", message("<w@x>", "Watched", "x"));
    b.engine.watch("work");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let found = std::iter::from_fn(|| b.events.recv_timeout(end.saturating_duration_since(std::time::Instant::now())).ok())
        .any(|e| matches!(e, Event::New(m) if m[0].subject == "Watched"));
    assert!(found);
    // Changed, it is synchronised at once, not followed twice
    b.events.try_iter().for_each(drop);
    b.engine.watch("work");
    assert_eq!(b.engine.watched.lock().unwrap().len(), 1);
    // The thread ends with its account
    b.engine.remove_account("work").unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !b.engine.watched.lock().unwrap().is_empty() { assert!(std::time::Instant::now() < end); std::thread::sleep(std::time::Duration::from_millis(5)); }
}

#[test]
fn changes_go_to_files_of_the_users() {
    let b = bench();
    let mut kb = Keybindings::preset("emacs");
    kb.tables.app.insert("compose".into(), vec!["F9".into()]);
    b.engine.set_keybindings(&kb).unwrap();
    b.engine.set_theme(":root { --bg: #000; }").unwrap();
    let s = b.engine.settings();
    assert_eq!((s.keybindings.as_str(), s.theme.as_str(), b.engine.files.keybindings("custom")), ("custom", "custom", kb));
    assert_eq!(b.engine.own().themes, ["custom"]);
    assert_eq!(Failure::from(Error::NotFound).key, "error_not_found");
    assert_eq!(b.engine.read(&lunch(&b), false).unwrap().thread.len(), 1);
}

#[test]
fn the_inboxes_together() {
    let b = bench();
    b.engine.save_account(None, Account { name: "home".into(), ..Account::guess("me@y.org") }, "secret").unwrap();
    b.engine.sync_all();
    let all = b.engine.mails(&Source::Inboxes).unwrap();
    assert_eq!(all.len(), inbox(&b).len() * 2);
    assert!(all.is_sorted_by(|a, b| a.date >= b.date) && all.iter().all(|e| e.id.folder == "INBOX"));
    let lunch = all.iter().find(|e| e.id.account == "home" && e.subject == "Lunch").unwrap();
    assert_eq!(lunch.extract, "Noon?");
    b.engine.act(std::slice::from_ref(&lunch.id), &Action::Star(true)).unwrap();
    assert_eq!(b.engine.mails(&Source::Starred).unwrap().iter().map(|e| &e.id).collect::<Vec<_>>(), [&lunch.id]);
    // Changed, an account keeps its place, so its colour
    b.engine.save_account(Some("work"), Account { full_name: "Me".into(), ..b.engine.accounts()[0].clone() }, "").unwrap();
    assert_eq!(b.engine.accounts().iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["work", "home"]);
}

#[test]
fn files_changed_in_the_program() {
    let b = bench();
    let (name, was) = b.engine.read_file(ConfigFile::Settings, "").unwrap();
    assert!(name == "settings.yaml" && was.contains("beside: true"));
    let text = was.replace("beside: true", "beside: false");
    // One that can't be read is refused, and the file is left as it was
    assert!(matches!(b.engine.save_file(ConfigFile::Settings, &was, "beside: ["), Err(Error::Storage(_))));
    assert_eq!(b.engine.read_file(ConfigFile::Settings, "").unwrap().1, was);
    assert_eq!((b.engine.save_file(ConfigFile::Settings, &was, &text), b.engine.settings().beside), (Ok(()), false));
    // What was changed elsewhere meanwhile is not lost
    assert_eq!(b.engine.save_file(ConfigFile::Settings, &was, &was), Err(Error::Config("error_file_changed")));
    for (which, wrong) in [(ConfigFile::Accounts, "- ["), (ConfigFile::Keybindings, "app: 3")] {
        let was = b.engine.read_file(which, "").unwrap().1;
        assert!(b.engine.save_file(which, &was, wrong).is_err(), "{wrong}");
        assert_eq!(b.engine.save_file(which, &was, &was), Ok(()));
    }
    let (name, was) = b.engine.read_file(ConfigFile::Theme, ":root { --bg: #fff; }").unwrap();
    b.engine.save_file(ConfigFile::Theme, &was, ":root { --bg: #000; }").unwrap();
    assert!(name == "custom.css" && b.engine.files.theme("custom").unwrap().contains("#000"));
}

#[test]
fn a_file_with_a_mistake_is_never_written_over() {
    let b = bench();
    let (settings, accounts) = (b.engine.paths.config.join("settings.yaml"), b.engine.paths.config.join("accounts.yaml"));
    let good = std::fs::read_to_string(&accounts).unwrap();
    for (path, wrong) in [(&settings, "theme: dark\nbeside: ["), (&accounts, "- [")] {
        std::fs::write(path, wrong).unwrap();
        // Started with it: the usual settings are used meanwhile
        if path == &settings { *b.engine.settings.write().unwrap() = Settings::default(); }
        assert!(b.engine.set_settings(Settings::default()).is_err() && b.engine.set_theme("x").is_err() && b.engine.set_keybindings(&Keybindings::default()).is_err());
        assert!(b.engine.save_account(None, Account { name: "home".into(), ..account() }, "secret").is_err() && b.engine.remove_account("work").is_err());
        let which = if path == &settings { ConfigFile::Settings } else { ConfigFile::Accounts };
        assert_eq!(b.engine.read_file(which, "").unwrap().1, wrong);
        // Repaired in the program
        b.engine.save_file(which, wrong, if path == &settings { "beside: false" } else { &good }).unwrap();
    }
    assert!(!b.engine.settings().beside && b.engine.accounts().len() == 1 && b.engine.files.names("themes").is_empty());
}

#[test]
fn a_long_synchronisation_leaves_the_other_accounts_alone() {
    let b = bench();
    b.engine.save_account(None, Account { name: "home".into(), ..Account::guess("me@y.org") }, "secret").unwrap();
    let turn = b.engine.turn("work");
    let long = turn.lock().unwrap();
    b.engine.sync("home");
    assert_eq!(b.engine.mails(&folder("home", "INBOX")).unwrap().len(), 2);
    // Nor when all are asked for
    b.events.try_iter().for_each(drop);
    std::thread::scope(|s| {
        s.spawn(|| b.engine.sync_all());
        let home_done = std::iter::from_fn(|| b.events.recv_timeout(std::time::Duration::from_secs(5)).ok()).any(|e| e == Event::Syncing("home".into(), false));
        drop(long);
        assert!(home_done);
    });
}

#[test]
fn a_file_is_not_written_while_another_has_a_mistake() {
    let b = bench();
    let (settings, accounts) = (b.engine.paths.config.join("settings.yaml"), b.engine.paths.config.join("accounts.yaml"));
    let good = std::fs::read_to_string(&accounts).unwrap();
    let new = good.replace("full_name: ''", "full_name: Me");
    assert_ne!(new, good);
    std::fs::write(&settings, "beside: [").unwrap();
    for _ in 0..2 { assert!(matches!(b.engine.save_file(ConfigFile::Accounts, &good, &new), Err(Error::Storage(e)) if e.starts_with("settings.yaml"))); }
    assert_eq!(std::fs::read_to_string(&accounts).unwrap(), good);
    // Both have one: repaired one after the other
    std::fs::write(&accounts, "- [").unwrap();
    assert_eq!(b.engine.save_file(ConfigFile::Accounts, "- [", &new), Ok(()));
    assert!(b.engine.accounts()[0].full_name.is_empty());
    assert_eq!(b.engine.save_file(ConfigFile::Settings, "beside: [", "beside: false"), Ok(()));
    assert_eq!((b.engine.settings().beside, b.engine.accounts()[0].full_name.as_str()), (false, "Me"));
}

#[test]
fn an_account_taken_out_by_hand_leaves_nothing() {
    let b = bench();
    b.engine.connect_contacts(CardServer { url: "https://dav.org".into(), login: "me".into(), account: "work".into() }, "").unwrap();
    let path = b.engine.paths.config.join("accounts.yaml");
    let was = std::fs::read_to_string(&path).unwrap();
    // Renamed: its password and its contacts follow
    let job = was.replace("name: work", "name: job");
    assert_eq!(b.engine.save_file(ConfigFile::Accounts, &was, &job), Ok(()));
    assert_eq!((b.engine.secrets.get("work"), b.engine.secrets.get("job")), (Err(Error::NoPassword), Ok("secret".into())));
    assert_eq!(b.engine.settings().contacts.account, "job");
    // The file is away: the password stays
    std::fs::remove_file(&path).unwrap();
    assert_eq!((b.engine.reload(), b.engine.accounts().len(), b.engine.secrets.get("job")), (Ok(true), 0, Ok("secret".into())));
    std::fs::write(&path, &job).unwrap();
    b.engine.reload().unwrap();
    assert_eq!(b.engine.save_file(ConfigFile::Accounts, &job, "[]"), Ok(()));
    assert_eq!(b.engine.secrets.get("job"), Err(Error::NoPassword));
    assert!(!b.engine.settings().contacts.is_set());
}

#[test]
fn files_changed_by_hand() {
    let b = bench();
    let read = |which| std::fs::read_to_string(b.engine.file_to_edit(which, ":root { --bg: #fff; }").unwrap()).unwrap();
    assert!(read(ConfigFile::Settings).contains("theme: metro"));
    assert!(read(ConfigFile::Accounts).contains("me@x.org"));
    // A profile and a theme of the user's are made from the built-in ones
    assert!(read(ConfigFile::Keybindings).contains("base: classic") && read(ConfigFile::Theme).contains("#fff"));
    assert_eq!((b.engine.settings().keybindings, b.engine.settings().theme), ("custom".into(), "custom".into()));
    assert_eq!(b.engine.read_again(), Ok(false));
    let path = b.engine.file_to_edit(ConfigFile::Settings, "").unwrap();
    std::fs::write(&path, "beside: false").unwrap();
    assert_eq!((b.engine.read_again(), b.engine.settings().beside), (Ok(true), false));
    std::fs::write(&path, "beside: [").unwrap();
    assert!(b.engine.read_again().is_err() && !b.engine.settings().beside);
    // An account taken out of the file: its mails leave the cache
    std::fs::write(&path, "").unwrap();
    std::fs::write(b.engine.file_to_edit(ConfigFile::Accounts, "").unwrap(), "[]").unwrap();
    assert_eq!(b.engine.read_again(), Ok(true));
    assert!(b.engine.accounts().is_empty() && b.engine.folders().unwrap().is_empty());
    // One added by hand is followed
    b.engine.secrets.set("home", "secret").unwrap();
    std::fs::write(b.engine.file_to_edit(ConfigFile::Accounts, "").unwrap(), "- name: home\n  email: me@y.org\n  imap: { host: imap.y.org }").unwrap();
    b.events.try_iter().for_each(drop);
    assert_eq!(b.engine.reload(), Ok(true));
    assert!(std::iter::from_fn(|| b.events.recv_timeout(std::time::Duration::from_secs(5)).ok()).any(|e| e == Event::Syncing("home".into(), false)));
}

#[test]
fn a_conversation_whose_middle_is_in_the_spam() {
    let b = bench();
    let answer = |id: &str, to: &str| String::from_utf8(message(id, "Re: Lunch", "x")).unwrap().replacen("Subject", &format!("References: {to}\r\nSubject"), 1).into_bytes();
    b.fake.world().put("Spam", answer("<b@x>", "<a@x>"));
    b.fake.world().put("INBOX", answer("<c@x>", "<b@x>"));
    b.engine.sync_all();
    let shown = || { let m = inbox(&b); mince_core::threads::group(&m).iter().map(|t| t.0.len()).max().unwrap() };
    assert_eq!(shown(), 2);
    // From either end, all three
    for m in inbox(&b).iter().filter(|e| e.subject.ends_with("Lunch")) { assert_eq!(b.engine.open(&m.id, false).map(|_| b.engine.conversation(m).unwrap().len()), Ok(3)); }
    b.engine.set_settings(Settings { conversations: false, ..b.engine.settings() }).unwrap();
    assert!(inbox(&b).iter().all(|e| e.subject != "Re: Lunch" || e.references == ["b@x"]));
}
