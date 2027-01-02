//! The cache brought up to date with the server: what is gone goes, what is new
//! is downloaded, the latest first, and the flags follow.

use crate::server::{RemoteFolder, Server};
use crate::store::Store;
use crate::Result;
use mince_core::mail::{Envelope, Flags, Folder, FolderKind, MailId};

/// Messages downloaded at once, held in memory with their attachments: shown as they come.
const BATCH: usize = 10;

/// The folders of `account`.
pub fn folders(server: &mut dyn Server, store: &Store, account: &str) -> Result<Vec<Folder>> {
    let mut found: Vec<Folder> = server.folders()?.into_iter().map(|RemoteFolder { name, attributes, sign }| {
        let label = utf7_imap::decode_utf7_imap(name.clone());
        Folder { account: account.into(), kind: FolderKind::guess(&label, &attributes), name, label, unread: 0, sign }
    }).collect();
    store.set_folders(account, &found)?;
    // The inbox is synchronised first
    found.sort_by_key(|f| f.kind);
    Ok(found)
}

/// A folder brought up to date; `more` is told after each batch. The mails new
/// since the last time (none the first time: they are not news).
pub fn folder(server: &mut dyn Server, store: &Store, account: &str, name: &str, more: &dyn Fn()) -> Result<Vec<Envelope>> {
    let remote = server.state(name)?;
    store.check_validity(account, name, remote.validity)?;
    let known = store.known(account, name)?;
    let id = |uid| MailId { account: account.into(), folder: name.into(), uid };
    let mut changed = false;
    for (uid, flags) in &known {
        match remote.flags.get(uid) {
            None => { store.remove(&id(*uid))?; changed = true; }
            Some(now) if now != flags => { store.set_flags(&id(*uid), *now)?; changed = true; }
            _ => {}
        }
    }
    if changed { more(); }
    let missing: Vec<u32> = remote.flags.keys().rev().copied().filter(|u| !known.iter().any(|(k, _)| k == u)).collect();
    let mut new = vec![];
    for batch in missing.chunks(BATCH) {
        let got = server.fetch(name, batch)?;
        let flags = |uid: u32| remote.flags.get(&uid).copied().unwrap_or(Flags::default());
        new.extend(store.add(got.into_iter().map(|(uid, raw)| (id(uid), flags(uid), raw)).collect())?);
        more();
    }
    // Not those of the mails known: there are none in an inbox kept empty
    let last = store.last(account, name)?;
    new.retain(|e| last.is_some_and(|l| e.id.uid > l));
    store.set_last(account, name, remote.flags.keys().max().copied().unwrap_or(0))?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{id, message, Fake};
    use std::cell::Cell;

    fn run(fake: &Fake, store: &Store) -> Vec<Envelope> { folder(&mut fake.clone(), store, "work", "INBOX", &|| ()).unwrap() }

    fn started() -> (Fake, Store) {
        let (fake, store) = (Fake::new(), Store::memory());
        for n in 1..=3 { fake.world().put("INBOX", message(&format!("<{n}@x>"), "S", "b")); }
        folders(&mut fake.clone(), &store, "work").unwrap();
        (fake, store)
    }

    #[test]
    fn folders_are_listed_the_inbox_first() {
        let (fake, store) = started();
        fake.world().folders.insert("Envoy&AOk-s".into(), Default::default());
        let found = folders(&mut fake.clone(), &store, "work").unwrap();
        assert_eq!(found[0].kind, FolderKind::Inbox);
        assert!(found.iter().any(|f| f.label == "Envoyés" && f.kind == FolderKind::Sent && f.name == "Envoy&AOk-s"));
        assert_eq!(store.folders().unwrap().len(), found.len());
    }

    #[test]
    fn only_what_changed_is_downloaded() {
        let (fake, store) = started();
        // The first time, nothing is news
        assert!(run(&fake, &store).is_empty());
        assert_eq!((store.known("work", "INBOX").unwrap().len(), fake.world().fetched), (3, 3));
        {
            let mut w = fake.world();
            w.put("INBOX", message("<4@x>", "New", "b"));
            let inbox = w.folders.get_mut("INBOX").unwrap();
            inbox.remove(&1);
            inbox.get_mut(&2).unwrap().0.seen = true;
        }
        let new = run(&fake, &store);
        assert_eq!(new.iter().map(|e| e.subject.as_str()).collect::<Vec<_>>(), ["New"]);
        assert_eq!(fake.world().fetched, 4);
        assert!(store.mail(&id(1)).unwrap().is_none());
        assert!(store.mail(&id(2)).unwrap().unwrap().0.flags.seen);
        assert!(run(&fake, &store).is_empty());
    }

    #[test]
    fn news_in_an_inbox_kept_empty() {
        let (fake, store) = started();
        run(&fake, &store);
        fake.world().folders.get_mut("INBOX").unwrap().clear();
        assert!(run(&fake, &store).is_empty());
        fake.world().folders.get_mut("INBOX").unwrap().insert(9, (Flags::default(), message("<9@x>", "New", "b")));
        assert_eq!((run(&fake, &store).len(), store.arrivals("work", "INBOX").unwrap()), (1, vec![MailId { uid: 9, ..id(1) }]));
    }

    #[test]
    fn everything_again_when_the_numbers_change() {
        let (fake, store) = started();
        run(&fake, &store);
        fake.world().validity = 2;
        assert!(run(&fake, &store).is_empty());
        assert_eq!(fake.world().fetched, 6);
    }

    #[test]
    fn told_after_each_batch() {
        let (fake, store) = started();
        for n in 0..BATCH { fake.world().put("INBOX", message(&format!("<n{n}@x>"), "S", "b")); }
        let told = Cell::new(0);
        folder(&mut fake.clone(), &store, "work", "INBOX", &|| told.set(told.get() + 1)).unwrap();
        assert_eq!(told.get(), 2);
        assert!(folder(&mut fake.clone(), &store, "work", "Gone", &|| ()).is_err());
    }
}
