//! The contacts: the server of the address books, followed in the background, and
//! what is changed there.

mod import;

use super::{Engine, Event};
use crate::carddav::{join, Client};
use crate::{Error, Result};
use mince_core::contact::{is_safe, sender, sort, CardServer, ContactId, Contacts, Typed};
use mince_core::mail::Envelope;
use mince_core::{vcard, Settings};
use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

/// What the failures of the contacts are told under.
const NAME: &str = "CardDAV";
/// The longest wait between two looks: a server just set is noticed after it.
const PAUSE: Duration = Duration::from_secs(5 * 60);

/// Where the password of the server is in the keyring, beside those of the mail accounts.
fn secret(server: &CardServer) -> String { format!("carddav {} {}", server.login, server.url) }

impl Engine {
    /// What the cache has of the contacts.
    pub fn contacts(&self) -> Result<Contacts> {
        let server = self.settings().contacts;
        if !server.is_set() { return Ok(Contacts::default()); }
        let mut all = self.store.contacts()?;
        sort(&mut all);
        Ok(Contacts { server, books: self.store.books()?, all })
    }

    /// The server of the contacts tried, then kept; how many contacts it has. An empty
    /// password keeps the one known, else is that of its mail account. No address: the contacts are only forgotten here.
    pub fn connect_contacts(&self, server: CardServer, password: &str) -> Result<usize> {
        let _one = self.contacts.lock().unwrap_or_else(PoisonError::into_inner);
        let was = self.settings().contacts;
        if server.is_set() {
            if !is_safe(&server.url) { return Err(Error::Config("error_contacts_not_encrypted")); }
            if password.is_empty() { self.bring_contacts(&server, &self.card_password(&server)?)?; } else {
                self.bring_contacts(&server, password)?;
                self.secrets.set(&secret(&server), password)?;
            }
        } else { self.store.set_books(&[])?; }
        self.set_settings(Settings { contacts: server.clone(), ..self.settings() })?;
        if was.is_set() && secret(&was) != secret(&server) { self.secrets.delete(&secret(&was))?; }
        self.tell(Event::Contacts);
        Ok(self.store.contacts()?.len())
    }

    /// The password of the server: its own, else that of the mail account it goes with.
    pub(super) fn card_password(&self, server: &CardServer) -> Result<String> {
        match self.secrets.get(&secret(server)) { Err(Error::NoPassword) if !server.account.is_empty() => self.secrets.get(&server.account), r => r }
    }

    /// The contacts looked for with the address and the password of the mails: those of `account`,
    /// or of each. How many there are; none when there is nothing to try, or a server already.
    /// A failure is only one where the provider is known to have contacts.
    pub fn find_contacts(&self, account: Option<&str>) -> Result<Option<usize>> {
        if self.settings().contacts.is_set() { return Ok(None); }
        let mut wrong = None;
        for a in self.mailboxes().into_iter().filter(|a| account.is_none_or(|n| a.name == n)) {
            let Some(server) = CardServer::of(&a) else { continue };
            match self.connect_contacts(server, "") {
                Ok(count) => return Ok(Some(count)),
                Err(e) => if CardServer::is_sure(&a) { wrong.get_or_insert(e); },
            }
        }
        wrong.map_or(Ok(None), Err)
    }

    /// The contacts brought up to date with the server, if there is one.
    pub fn sync_contacts(&self) -> Result<()> {
        let _one = self.contacts.lock().unwrap_or_else(PoisonError::into_inner);
        let server = self.settings().contacts;
        if !server.is_set() { return Ok(()); }
        self.bring_contacts(&server, &self.card_password(&server)?)?;
        self.tell(Event::Contacts);
        Ok(())
    }

    /// The same, a failure told by an event.
    pub(super) fn sync_contacts_told(&self) -> bool {
        self.sync_contacts().map_err(|e| self.tell(Event::Failed(NAME.into(), e))).is_ok()
    }

    fn bring_contacts(&self, server: &CardServer, password: &str) -> Result<()> {
        let client = Client::new(&*self.network, server, password);
        let books = client.books(&server.url)?;
        if books.is_empty() { return Err(Error::Config("error_no_book")); }
        self.store.set_books(&books)?;
        for b in books {
            let (there, here) = (client.list(&b.url)?, self.store.etags(&b.url)?);
            let gone: Vec<String> = here.iter().filter(|(h, _)| !there.iter().any(|(t, _)| t == h)).map(|(h, _)| h.clone()).collect();
            // Without an etag, nothing tells whether it changed
            let known: HashSet<_> = here.into_iter().filter(|(_, etag)| !etag.is_empty()).collect();
            let new: Vec<String> = there.into_iter().filter(|c| !known.contains(c)).map(|(h, _)| h).collect();
            self.store.change_cards(&b.url, &client.cards(&b.url, &new)?, &gone)?;
        }
        Ok(())
    }

    /// The contact `id` changed on the server, or a new one made in `book` (the first one
    /// that can be written when it is empty).
    pub fn save_contact(&self, id: Option<&ContactId>, book: &str, typed: &Typed) -> Result<ContactId> {
        let was = match id { Some(id) => self.store.card(id)?.and_then(|c| vcard::read(id.clone(), &c.text)).map(|c| Typed::of(&c)), None => None };
        typed.check_from(&was.unwrap_or_default()).map_err(Error::Config)?;
        self.on_server(|client| {
            let (id, etag, card) = match id {
                Some(id) => { let was = self.store.card(id)?.ok_or(Error::NotFound)?; (id.clone(), Some(was.etag), vcard::edit(&was.text, typed)) }
                None => {
                    let book = self.store.books()?.into_iter().find(|b| b.writable && (book.is_empty() || b.url == book)).ok_or(Error::Config("error_book_locked"))?.url;
                    let uid = uid();
                    (ContactId { href: join(&format!("{}/", book.trim_end_matches('/')), &format!("{uid}.vcf")), book }, None, vcard::new(&uid, typed))
                }
            };
            client.put(&id.href, etag.as_deref(), &card)?;
            // As the server keeps it, with its new etag
            match client.cards(&id.book, std::slice::from_ref(&id.href)) {
                Ok(cards) => self.store.change_cards(&id.book, &cards, &[])?,
                // It is written: the next look brings it
                Err(e) => self.tell(Event::Failed(NAME.into(), e)),
            }
            Ok(id)
        })
    }

    /// Who wrote the mails `received` put in the contacts, when the settings ask for it: not
    /// those already there, the user, nor the programs. A failure is told by an event.
    // shortcut: one missed for want of a network comes with their next mail; to keep a list if that is not enough
    pub(super) fn collect_senders(&self, received: &[Envelope]) {
        let s = self.settings();
        if !s.collect_contacts || !s.contacts.is_set() || received.is_empty() { return; }
        let _one = self.collecting.lock().unwrap_or_else(PoisonError::into_inner);
        let collect = || -> Result<()> {
            let Contacts { books, all, .. } = self.contacts()?;
            let mine = self.accounts().into_iter().map(|a| a.email);
            let mut known: HashSet<String> = all.into_iter().flat_map(|c| c.emails).map(|e| e.value).chain(mine).map(|e| e.to_lowercase()).collect();
            // The book the settings name, if it is one
            let book = books.iter().find(|b| b.writable && b.url.trim_end_matches('/') == s.contacts.url.trim_end_matches('/')).map_or("", |b| &b.url);
            for e in received {
                if sender::is_automatic(&e.from.email) || !known.insert(e.from.email.to_lowercase()) { continue; }
                let text = self.open(&e.id, false).map(|m| m.text).unwrap_or_default();
                let typed = sender::of(&e.from, &text);
                if typed.check().is_ok() { self.save_contact(None, book, &typed)?; }
            }
            Ok(())
        };
        if let Err(e) = collect() { self.tell(Event::Failed(NAME.into(), e)); }
    }

    /// The contact deleted, on the server too.
    pub fn delete_contact(&self, id: &ContactId) -> Result<()> {
        self.on_server(|client| {
            let was = self.store.card(id)?.ok_or(Error::NotFound)?;
            client.delete(&was.href, &was.etag)?;
            self.store.change_cards(&id.book, &[], std::slice::from_ref(&id.href))
        })
    }

    /// `work` done on the server; changed elsewhere meanwhile, the contacts are brought up to date.
    fn on_server<T>(&self, work: impl FnOnce(&Client) -> Result<T>) -> Result<T> {
        let done = {
            let _one = self.contacts.lock().unwrap_or_else(PoisonError::into_inner);
            let server = self.settings().contacts;
            work(&Client::new(&*self.network, &server, &self.card_password(&server)?))
        };
        match &done {
            Ok(_) => self.tell(Event::Contacts),
            Err(Error::Config("error_contact_changed") | Error::NotFound) => { self.sync_contacts_told(); }
            Err(_) => {}
        }
        match done { Err(Error::Server(e)) if e.ends_with(" 403") => Err(Error::Config("error_book_locked")), d => d }
    }

    /// The contacts followed in the background until the program ends.
    pub fn watch_contacts(self: &Arc<Self>) {
        let engine = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut well = true;
            while let Some(e) = engine.upgrade() {
                // The same failure is told once
                well = if well { e.sync_contacts_told() } else { e.sync_contacts().is_ok() };
                let every = Duration::from_secs(u64::from(e.settings().sync_minutes) * 60).min(PAUSE);
                drop(e);
                std::thread::sleep(every);
            }
        });
    }
}

/// A name no other card has.
fn uid() -> String {
    let [a, b] = [(); 2].map(|()| RandomState::new().hash_one(std::time::SystemTime::now()));
    format!("{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}", a >> 32, a >> 16 & 0xffff, a & 0xfff, b >> 48 & 0xfff, b & 0xffff_ffff_ffff)
}
