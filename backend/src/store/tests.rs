use super::*;
use crate::testing::{id, message, MIXED};

fn folder(name: &str, kind: FolderKind) -> Folder { Folder { account: "work".into(), name: name.into(), label: name.into(), kind, unread: 0, sign: None } }

fn store() -> Store {
    let s = Store::memory();
    s.set_folders("work", &[folder("Work", FolderKind::Other), folder("INBOX", FolderKind::Inbox), folder("Trash", FolderKind::Trash)]).unwrap();
    s.add(vec![(id(1), Flags::default(), message("<a@x>", "Déjeuner", "On mange à midi")), (id(2), Flags { seen: true, ..Flags::default() }, MIXED.to_vec())]).unwrap();
    s
}

fn uids(mails: &[Envelope]) -> Vec<u32> { mails.iter().map(|e| e.id.uid).collect() }

#[test]
fn folders_in_order_with_their_unread() {
    let s = store();
    assert_eq!(s.folders().unwrap().iter().map(|f| (f.name.clone(), f.unread)).collect::<Vec<_>>(), [("INBOX".into(), 1), ("Trash".into(), 0), ("Work".into(), 0)]);
    assert_eq!(s.folder_of("work", FolderKind::Trash).unwrap().as_deref(), Some("Trash"));
    assert_eq!(s.folder_of("work", FolderKind::Sent).unwrap(), None);
}

#[test]
fn a_mail_kept_found_and_removed() {
    let s = store();
    let (e, raw) = s.mail(&id(1)).unwrap().unwrap();
    assert_eq!((e.subject.as_str(), raw.starts_with(b"From")), ("Déjeuner", true));
    s.set_flags(&id(1), Flags { starred: true, ..Flags::default() }).unwrap();
    assert!(s.mail(&id(1)).unwrap().unwrap().0.flags.starred);
    assert_eq!(uids(&s.list("work", "INBOX", 10).unwrap()), [1, 2]);
    assert_eq!(s.list("work", "INBOX", 1).unwrap().len(), 1);
    s.remove(&id(1)).unwrap();
    s.remove(&id(1)).unwrap();
    assert!(s.mail(&id(1)).unwrap().is_none());
    assert!(s.search(&Query::parse("midi"), 10).unwrap().is_empty());
}

#[test]
fn adding_twice_changes_nothing() {
    let s = store();
    s.add(vec![(id(1), Flags::default(), message("<a@x>", "Déjeuner", "autre"))]).unwrap();
    assert_eq!(s.known("work", "INBOX").unwrap().len(), 2);
    assert!(s.search(&Query::parse("autre"), 10).unwrap().is_empty());
}

#[test]
fn searches() {
    let s = store();
    for (query, found) in [("dejeuner", vec![1]), ("DÉJ mid", vec![1]), ("ann@x.org", vec![1, 2]), ("hello", vec![2]), ("midi hello", vec![]), ("", vec![]), ("\" OR *", vec![1, 2]), ("subject:x", vec![]), ("-", vec![]), ("objet:dej", vec![1]), ("de:ann", vec![1, 2]), ("de:c@x.org", vec![]), ("à:c@x.org", vec![2]),
        ("pj:oui", vec![2]), ("lu:non mid", vec![1]), ("dans:inbox", vec![1, 2]), ("tag:work", vec![]),
        ("-midi", vec![2]), ("ann -objet:dej", vec![2]), ("-pj:oui", vec![1]), ("-hello -midi", vec![]), ("-\"on mange\" de:ann", vec![2]), ("-rien", vec![1, 2])] {
        assert_eq!(uids(&s.search(&Query::parse(query), 10).unwrap()), found, "{query}");
    }
}

#[test]
fn numbers_of_another_validity_are_forgotten() {
    let s = store();
    s.check_validity("work", "INBOX", 7).unwrap();
    assert!(s.known("work", "INBOX").unwrap().is_empty());
    s.add(vec![(id(1), Flags::default(), message("<a@x>", "S", "b"))]).unwrap();
    s.check_validity("work", "INBOX", 7).unwrap();
    assert_eq!(s.known("work", "INBOX").unwrap().len(), 1);
    // The first one known changes nothing, another does
    assert!(!s.renumbered() && s.is_valid("work", "INBOX", 7).unwrap() && !s.is_valid("work", "INBOX", 8).unwrap());
    s.check_validity("work", "INBOX", 8).unwrap();
    assert!(s.renumbered() && !s.renumbered());
}

#[test]
fn folders_gone_take_their_mails() {
    let s = store();
    s.set_folders("work", &[folder("Work", FolderKind::Other)]).unwrap();
    assert!(s.mail(&id(2)).unwrap().is_none());
    s.remove_account("work").unwrap();
    assert!(s.folders().unwrap().is_empty());
}

#[test]
fn conversations_across_folders() {
    let s = store();
    let answer = String::from_utf8(message("<b@x>", "Re", "oui")).unwrap().replacen("Subject", "References: <a@x>\r\nSubject", 1).into_bytes();
    let at = |folder: &str, uid| MailId { folder: folder.into(), ..id(uid) };
    s.add(vec![(at("Work", 5), Flags::default(), answer.clone()), (at("Trash", 6), Flags::default(), answer)]).unwrap();
    let first = s.mail(&id(1)).unwrap().unwrap().0;
    // A mail in two folders is shown once
    assert_eq!(s.conversation(&first).unwrap().len(), 2);
    let alone = s.mail(&id(2)).unwrap().unwrap().0;
    assert_eq!(uids(&s.conversation(&alone).unwrap()), [2]);
    assert_eq!(s.since(1, &[FolderKind::Trash]).unwrap().len(), 2);
}

#[test]
fn files_written_are_remembered() {
    let s = store();
    s.set_file("a.org", -3).unwrap();
    assert_eq!((s.file("a.org").unwrap(), s.files().unwrap().len()), (Some(-3), 1));
    s.forget_file("a.org").unwrap();
    assert_eq!(s.file("a.org").unwrap(), None);
}

#[test]
fn a_damaged_cache_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/mail.db");
    Store::open(&path).unwrap().set_folders("a", &[folder("X", FolderKind::Other)]).unwrap();
    assert_eq!(Store::open(&path).unwrap().folders().unwrap().len(), 1);
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(dir.path().join("sub")).unwrap().permissions()) & 0o777, 0o700);
    // One of the version before keeps its mails
    Connection::open(&path).unwrap().execute_batch("INSERT INTO files VALUES ('a.org', 1, 0); ALTER TABLE files DROP COLUMN old; ALTER TABLE folders DROP COLUMN sign; ALTER TABLE folders DROP COLUMN last; ALTER TABLE mails DROP COLUMN arrived; PRAGMA user_version = 2").unwrap();
    assert_eq!(Store::open(&path).unwrap().folders().unwrap(), [Folder { account: "a".into(), ..folder("X", FolderKind::Other) }]);
    let s = Store::open(&path).unwrap();
    assert!(s.is_old("a.org").unwrap() && !s.is_old("b.org").unwrap());
    s.set_file("a.org", 2).unwrap();
    assert!(!s.is_old("a.org").unwrap());
    drop(s);
    std::fs::write(&path, "not a database, for sure").unwrap();
    assert!(Store::open(&path).unwrap().folders().unwrap().is_empty());
}
