//! What the interfaces ask: the mails shown, what is done to them, the mails
//! written and sent, the accounts. Each call may take the time of the network:
//! the interfaces make them away from what draws the screen.

use crate::config::{read, write, Files, Paths};
use crate::folder::{self, Synced};
use crate::forwarded::Forwarded;
use crate::secrets::Secrets;
use crate::server::{Connect, Flag, Server};
use crate::store::Store;
use crate::{parse, smtp, sync, Error, Result};
use mince_core::contact::CardServer;
use mince_core::account::{answering, mailboxes, Account};
use mince_core::compose::{Draft, Quoted, Start};
use mince_core::mail::{Envelope, FolderKind, Mail, MailId};
use mince_core::keybindings::{Keybindings, PRESETS};
use mince_core::options::{Own, THEMES};
use mince_core::query::Query;
use mince_core::signature::Signature;
use mince_core::wire::{ConfigFile, Failure, Opened, Saved, Source, Suggestion};
use mince_core::{Format, Settings};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc::Sender, Arc, Mutex, PoisonError, RwLock};

mod accounts;
mod acts;
mod contacts;
mod conversations;
mod folders;
mod outbox;
mod connection;
mod signatures;
mod update;
mod watch;
mod writing;

/// What the interfaces are told while the accounts are synchronised.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The mails shown may have changed.
    Changed,
    /// A synchronisation of this account starts, or ends.
    Syncing(String, bool),
    /// New mails in an inbox.
    New(Vec<Envelope>),
    Failed(String, Error),
    /// The contacts may have changed.
    Contacts,
}

/// The name of the profile and of the theme made when a built-in one is changed.
const OWN: &str = "custom";

impl From<Error> for Failure {
    fn from(e: Error) -> Self { let (key, detail) = e.text(); Self { key: key.into(), detail: detail.into() } }
}

/// The mails listed at once.
const LIMIT: usize = 5000;

pub struct Engine {
    pub paths: Paths,
    pub files: Files,
    settings: RwLock<Settings>,
    accounts: RwLock<Vec<Account>>,
    store: Store,
    secrets: Box<dyn Secrets>,
    network: Box<dyn Connect>,
    events: Mutex<Sender<Event>>,
    /// The synchronisations of each account, one at a time.
    syncing: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// The same for the files of the recent mails.
    recent: Mutex<()>,
    /// The same for the contacts.
    contacts: Mutex<()>,
    /// The same for the contacts made from the mails received.
    collecting: Mutex<()>,
    /// The accounts followed in the background.
    watched: Mutex<HashSet<String>>,
    /// What undoes the last actions.
    history: acts::History,
    /// The mails about to leave.
    outbox: outbox::Outbox,
}

impl Engine {
    pub fn new(paths: Paths, secrets: Box<dyn Secrets>, network: Box<dyn Connect>, events: Sender<Event>) -> Result<Arc<Self>> {
        let files = Files(paths.config.clone());
        let store = Store::open(&paths.cache.join("mail.db"))?;
        let ((settings, wrong), accounts) = (files.settings(), files.accounts()?);
        // Without the settings, the folder of the drafts is not known
        if wrong.is_none() { Forwarded(paths.cache.join("forwarded")).clean(&Synced(paths.synced(&settings)), chrono::Utc::now()); }
        Ok(Arc::new(Self {
            paths, files, store, secrets, network, settings: RwLock::new(settings), accounts: RwLock::new(accounts),
            events: Mutex::new(events), syncing: Mutex::default(), recent: Mutex::new(()), contacts: Mutex::new(()), collecting: Mutex::new(()), watched: Mutex::default(), history: Default::default(), outbox: Default::default(),
        }))
    }

    fn tell(&self, e: Event) { let _ = self.events.lock().unwrap_or_else(PoisonError::into_inner).send(e); }

    fn connect(&self, account: &str) -> Result<Box<dyn Server>> {
        self.network.server(&self.account(account)?, &self.secrets.get(account)?)
    }

    // Mails shown

    pub fn folders(&self) -> Result<Vec<mince_core::mail::Folder>> { self.store.folders() }

    /// The mails of `source`, the latest first; the drafts are files, see `drafts`.
    pub fn mails(&self, source: &Source) -> Result<Vec<Envelope>> {
        let mut mails = match source {
            Source::None | Source::Drafts => return Ok(vec![]),
            Source::Inboxes => self.store.inboxes(LIMIT)?,
            Source::Starred => self.store.starred(LIMIT)?,
            Source::Folder { account, name } => self.store.list(account, name, LIMIT)?,
            Source::Search(query) => self.store.search(&Query::parse(query), LIMIT)?,
        };
        // What ties them may be in another folder
        if self.settings().conversations { self.store.links()?.join(&mut mails); }
        Ok(mails)
    }

    fn source(&self, id: &MailId) -> Result<(Envelope, Vec<u8>)> { self.store.mail(id)?.ok_or(Error::NotFound) }

    /// The mail `id`; `images`: those of the Internet too.
    pub fn open(&self, id: &MailId, images: bool) -> Result<Mail> {
        let (e, raw) = self.source(id)?;
        Ok(parse::mail(e, &raw, images || self.settings().remote_images))
    }

    /// The mail `id` as Markdown, for the terminal.
    pub fn open_as_text(&self, id: &MailId) -> Result<(Mail, Format)> {
        let (e, raw) = self.source(id)?;
        let mut mail = parse::mail(e, &raw, false);
        if let Some(h) = parse::source_html(&raw) { mail.text = crate::html::to_markup(&h, Format::Markdown); }
        Ok((mail, Format::Markdown))
    }

    /// The mail `id` with its conversation.
    pub fn read(&self, id: &MailId, images: bool) -> Result<Opened> {
        let mail = self.open(id, images)?;
        Ok(Opened { thread: self.conversation(&mail.envelope)?, mail })
    }

    pub fn conversation(&self, e: &Envelope) -> Result<Vec<Envelope>> { self.store.conversation(e) }

    // Their files

    /// The mail and its attachments kept in the synced folder.
    pub fn keep(&self, id: &MailId, format: Format) -> Result<PathBuf> {
        let (e, raw) = self.source(id)?;
        self.synced().keep(&parse::mail(e, &raw, false), &raw, format)
    }

    /// The attachments saved in `dir`: the one of number `index`, or all.
    pub fn save_attachments(&self, id: &MailId, index: Option<usize>, dir: &std::path::Path) -> Result<Vec<PathBuf>> {
        let (_, raw) = self.source(id)?;
        match index {
            None => folder::save_attachments(&raw, dir),
            Some(i) => { let (name, content) = parse::attachment(&raw, i).ok_or(Error::NotFound)?; Ok(vec![folder::save(dir, &name, &content)?]) }
        }
    }

}

#[cfg(test)]
mod tests;
