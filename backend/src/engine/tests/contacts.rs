//! The contacts, with a server of address books in memory.

use super::*;
use mince_core::contact::{CardServer, Contact, ContactId, Typed};

const ANN: &str = "/books/me/main/ann.vcf";

fn card(name: &str, more: &str) -> String { format!("BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{name}\r\nN:{name};;;;\r\nFN:{name}\r\n{more}END:VCARD\r\n") }

fn put(b: &Bench, href: &str, card: String) { let mut w = b.fake.world(); let n = w.cards.get(href).map_or(1, |(n, _)| n + 1); w.cards.insert(href.into(), (n, card)); }

fn server() -> CardServer { CardServer::typed("dav.org", "me") }

fn connected() -> Bench {
    let b = bench();
    put(&b, ANN, card("Ann", "EMAIL:ann@x.org\r\nX-KEPT:1\r\n"));
    put(&b, "/books/me/team/zoe.vcf", card("Zoé", ""));
    assert_eq!(b.engine.connect_contacts(server(), "secret"), Ok(2));
    b
}

fn names(b: &Bench) -> Vec<String> { b.engine.contacts().unwrap().all.iter().map(|c| c.shown().to_string()).collect() }

fn id(b: &Bench, name: &str) -> ContactId { b.engine.contacts().unwrap().all.into_iter().find(|c: &Contact| c.name == name).unwrap().id }

fn typed(first: &str) -> Typed { Typed { first: first.into(), emails: "new@x.org".into(), ..Typed::default() } }

#[test]
fn connected_only_once_it_works() {
    let b = bench();
    assert!(b.engine.contacts().unwrap().all.is_empty() && b.engine.sync_contacts().is_ok());
    assert!(matches!(b.engine.connect_contacts(server(), "wrong"), Err(Error::Login(_))));
    assert_eq!(b.engine.connect_contacts(server(), ""), Err(Error::NoPassword));
    assert_eq!(b.engine.connect_contacts(CardServer::typed("http://dav.org", "me"), "secret"), Err(Error::Config("error_contacts_not_encrypted")));
    assert!(!b.engine.settings().contacts.is_set());
    let b = connected();
    assert_eq!(names(&b), ["Ann", "Zoé"]);
    assert_eq!(b.engine.contacts().unwrap().writable().len(), 1);
    let text = std::fs::read_to_string(b.engine.paths.config.join("settings.yaml")).unwrap();
    assert!(text.contains("https://dav.org") && !text.contains("secret"));
    // The password known is kept; forgotten with the server, whose cards stay
    assert_eq!(b.engine.connect_contacts(server(), ""), Ok(2));
    assert_eq!(b.engine.connect_contacts(CardServer::default(), ""), Ok(0));
    assert!(names(&b).is_empty() && b.fake.world().cards.len() == 2);
    assert_eq!(b.engine.connect_contacts(server(), ""), Err(Error::NoPassword));
}

#[test]
fn followed_both_ways() {
    let b = connected();
    let made = b.engine.save_contact(None, "", &typed("Bob")).unwrap();
    assert!(made.href.starts_with("https://dav.org/books/me/main/") && names(&b) == ["Ann", "Bob", "Zoé"]);
    b.engine.save_contact(Some(&id(&b, "Ann")), "", &typed("Anna")).unwrap();
    assert!(b.fake.world().cards[ANN].1.contains("X-KEPT:1") && b.fake.world().cards[ANN].1.contains("new@x.org"));
    b.engine.delete_contact(&made).unwrap();
    assert_eq!((names(&b), b.fake.world().cards.len()), (vec!["Anna".to_string(), "Zoé".into()], 2));
    // Changed, added and deleted by another program
    put(&b, ANN, card("Annie", ""));
    put(&b, "/books/me/main/d.vcf", card("Dan", ""));
    b.fake.world().cards.remove("/books/me/team/zoe.vcf");
    b.engine.sync_all();
    assert_eq!(names(&b), ["Annie", "Dan"]);
}

#[test]
fn what_another_program_changed_is_not_written_over() {
    let b = connected();
    let ann = id(&b, "Ann");
    put(&b, ANN, card("Annie", ""));
    let changed = Err(Error::Config("error_contact_changed"));
    assert_eq!(b.engine.save_contact(Some(&ann), "", &typed("X")), changed);
    // Brought up to date by then: the change can be done again
    assert_eq!(names(&b), ["Annie", "Zoé"]);
    put(&b, ANN, card("Anouk", ""));
    assert_eq!(b.engine.delete_contact(&ann), Err(Error::Config("error_contact_changed")));
    b.engine.delete_contact(&ann).unwrap();
    assert_eq!(b.engine.delete_contact(&ann), Err(Error::NotFound));
    for r in [b.engine.delete_contact(&id(&b, "Zoé")), b.engine.save_contact(Some(&id(&b, "Zoé")), "", &typed("X")).map(|_| ()), b.engine.save_contact(None, "https://dav.org/books/me/team/", &typed("X")).map(|_| ())] { assert_eq!(r, Err(Error::Config("error_book_locked"))); }
    assert_eq!(b.engine.save_contact(None, "", &Typed::default()), Err(Error::Config("error_contact_empty")));
}

#[test]
fn a_failure_keeps_what_is_known() {
    let b = connected();
    b.fake.world().down = true;
    assert!(matches!(b.engine.sync_contacts(), Err(Error::Network(_))));
    assert!(matches!(b.engine.save_contact(None, "", &typed("X")), Err(Error::Network(_))));
    assert_eq!(names(&b), ["Ann", "Zoé"]);
    b.events.try_iter().for_each(drop);
    b.fake.world().down = false;
    b.engine.watch_contacts();
    assert_eq!(b.events.recv_timeout(std::time::Duration::from_secs(5)), Ok(Event::Contacts));
}

#[test]
fn found_with_the_login_of_the_mails() {
    let b = bench();
    put(&b, ANN, card("Ann", ""));
    // Its provider is not known: nothing found is no failure
    assert_eq!(b.engine.find_contacts(None), Ok(None));
    b.fake.world().pages.insert("https://imap.dav.org".into(), "https://dav.org/".into());
    b.engine.save_account(None, Account { name: "home".into(), login: "me".into(), ..Account::guess("me@dav.org") }, "secret").unwrap();
    assert_eq!(b.engine.find_contacts(Some("work")), Ok(None));
    assert_eq!(b.engine.find_contacts(Some("home")), Ok(Some(1)));
    assert_eq!((names(&b), b.engine.find_contacts(None)), (vec!["Ann".to_string()], Ok(None)));
    // Elsewhere it is told
    let b = bench();
    b.engine.save_account(None, Account { name: "ch".into(), ..Account::guess("me@ik.me") }, "secret").unwrap();
    assert!(matches!(b.engine.find_contacts(Some("ch")), Err(Error::Login(_))) && !b.engine.settings().contacts.is_set());
}

#[test]
fn with_the_password_of_the_mails() {
    let b = bench();
    put(&b, ANN, card("Ann", ""));
    let mine = CardServer { account: "work".into(), ..server() };
    assert_eq!(b.engine.connect_contacts(mine, ""), Ok(1));
    // It is not kept twice, and follows the account when it is renamed
    assert_eq!(b.engine.connect_contacts(server(), ""), Err(Error::NoPassword));
    b.engine.save_account(Some("work"), Account { name: "job".into(), ..account() }, "").unwrap();
    assert_eq!((b.engine.settings().contacts.account.as_str(), b.engine.sync_contacts()), ("job", Ok(())));
    b.engine.remove_account("job").unwrap();
    assert!(!b.engine.settings().contacts.is_set() && names(&b).is_empty());
}

#[test]
fn who_writes_is_put_in_the_contacts() {
    let b = connected();
    let from = |id: &str, from: &str, text: &str| String::from_utf8(message(id, "Hi", text)).unwrap().lines().map(|l| if l.starts_with("From:") { format!("From: {from}\r\n") } else { format!("{}\r\n", l.trim_end()) }).collect::<String>().into_bytes();
    let receive = |id: &str, who: &str| { b.fake.world().put("INBOX", from(id, who, "Bye\nTel 06 12 34 56 78")); b.engine.sync_all(); };
    b.engine.sync_all();
    receive("<k0@x>", "Off Yet <off@x.org>");
    assert_eq!(names(&b), ["Ann", "Zoé"]);
    b.engine.set_settings(Settings { collect_contacts: true, ..b.engine.settings() }).unwrap();
    // Neither a program, the user, nor one already there
    for (n, who) in ["Bob Lee <bob@x.org>", "Bob <BOB@x.org>", "No <no-reply@x.org>", "Me <me@x.org>", "Other <ANN@x.org>"].iter().enumerate() { receive(&format!("<k{}@x>", n + 1), who); }
    assert_eq!(names(&b), ["Ann", "Bob Lee", "Zoé"]);
    let bob = b.engine.contacts().unwrap().all.into_iter().find(|c| c.name == "Bob Lee").unwrap();
    assert_eq!((bob.first.as_str(), bob.last.as_str(), bob.emails[0].value.as_str(), bob.phones[0].value.as_str()), ("Bob", "Lee", "bob@x.org", "06 12 34 56 78"));
    assert!(bob.id.book.ends_with("/main/") && b.fake.world().cards.len() == 3);
    // Not those of the spam
    b.fake.world().put("Spam", from("<k9@x>", "Spam <spam@x.org>", "x"));
    b.engine.sync_all();
    assert_eq!(names(&b).len(), 3);
}

const MAIN: &str = "https://dav.org/books/me/main/";

fn file(b: &Bench, text: &str) -> std::path::PathBuf { let path = b.engine.paths.config.join("in.csv"); std::fs::write(&path, text).unwrap(); path }

#[test]
fn imported_beside_or_in_place() {
    let b = connected();
    let path = file(&b, "First Name,Labels,E-mail 1 - Value\nBob,Amis ::: * myContacts,bob@x.org\nCid,,c@x.org\n,Amis,\n");
    assert_eq!(b.engine.read_import(&path).unwrap(), mince_core::contact::ImportFile { path: path.display().to_string(), count: 2, without: 1 });
    let done = b.engine.import_contacts(&path, MAIN, false).unwrap();
    assert_eq!((done.added, done.removed, done.backup.as_str(), names(&b)), (2, 0, "", ["Ann", "Bob", "Cid", "Zoé"].map(String::from).to_vec()));
    assert_eq!(b.engine.contacts().unwrap().all[1].labels, ["Amis"]);
    // One changed elsewhere is seen before: it is saved as it is now. The other books are left alone
    put(&b, ANN, card("Anna", "X-KEPT:2\r\n"));
    let done = b.engine.import_contacts(&path, MAIN, true).unwrap();
    assert_eq!((done.added, done.removed, names(&b)), (2, 3, ["Bob", "Cid", "Zoé"].map(String::from).to_vec()));
    let saved = std::fs::read_to_string(done.backup).unwrap();
    assert!(saved.contains("X-KEPT:2") && saved.contains("FN:Bob") && saved.matches("END:VCARD\r\n").count() == 3);
    assert_eq!(b.fake.world().cards.len(), 3);
}

#[test]
fn an_import_that_fails_changes_nothing() {
    let b = connected();
    let many: String = (0..40).map(|i| format!("N{i},{i}\n")).collect();
    let path = file(&b, &format!("name,phone\n{many}REFUSED,1\n"));
    let before = b.fake.world().cards.clone();
    assert!(matches!(b.engine.import_contacts(&path, MAIN, true), Err(Error::Server(_))));
    assert_eq!((&b.fake.world().cards, names(&b)), (&before, vec!["Ann".to_string(), "Zoé".into()]));
    // Not a book that can be written, not a file of contacts, no file
    assert_eq!(b.engine.import_contacts(&path, "https://dav.org/books/me/team/", true), Err(Error::Config("error_book_locked")));
    assert_eq!(b.engine.import_contacts(&file(&b, "a,b\n1,2"), MAIN, true), Err(Error::Config("error_csv_unknown")));
    assert!(matches!(b.engine.read_import(&b.engine.paths.config.join("none.csv")), Err(Error::Storage(_))));
    assert_eq!(b.fake.world().cards, before);
}
