//! What the interfaces ask: the mails shown, what is done to them, the mails
//! written and sent, the accounts. Each call may take the time of the network:
//! the interfaces make them away from what draws the screen.

use crate::config::{Files, Paths};
use crate::folder::{self, Synced};
use crate::secrets::Secrets;
use crate::server::{Connect, Flag, Server};
use crate::store::Store;
use crate::{parse, smtp, sync, Error, Result};
use mince_core::account::{answering, mailboxes, Account};
use mince_core::compose::{Draft, Quoted, Start};
use mince_core::mail::{Envelope, FolderKind, Mail, MailId};
use mince_core::keybindings::{Keybindings, PRESETS};
use mince_core::options::{Own, THEMES};
use mince_core::query::Query;
use mince_core::wire::{ConfigFile, Failure, Opened, Saved, Source, Suggestion};
use mince_core::{Format, Settings};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{mpsc::Sender, Arc, Mutex, PoisonError, RwLock};

mod acts;
mod contacts;
mod folders;
mod outbox;
mod watch;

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
    /// The synchronisations of an account, one at a time.
    syncing: Mutex<()>,
    /// The same for the contacts.
    contacts: Mutex<()>,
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
        let (settings, accounts) = (files.settings().0, files.accounts()?);
        Ok(Arc::new(Self {
            paths, files, store, secrets, network, settings: RwLock::new(settings), accounts: RwLock::new(accounts),
            events: Mutex::new(events), syncing: Mutex::new(()), contacts: Mutex::new(()), watched: Mutex::default(), history: Default::default(), outbox: Default::default(),
        }))
    }

    fn tell(&self, e: Event) { let _ = self.events.lock().unwrap_or_else(PoisonError::into_inner).send(e); }

    // Settings and accounts

    /// The names of the files of the user's.
    pub fn own(&self) -> Own {
        Own { themes: self.files.names("themes"), keybindings: self.files.names("keybindings"), languages: self.files.names("languages") }
    }

    /// The shortcuts changed, in the profile of the user's in use: one is made
    /// from a built-in profile.
    pub fn set_keybindings(&self, kb: &Keybindings) -> Result<()> {
        let mut s = self.settings();
        if PRESETS.contains(&s.keybindings.as_str()) { s.keybindings = OWN.into(); }
        self.files.save_keybindings(&s.keybindings, kb)?;
        self.set_settings(s)
    }

    /// The theme changed, in a file of the user's as the shortcuts are.
    pub fn set_theme(&self, css: &str) -> Result<()> {
        let mut s = self.settings();
        if THEMES.contains(&s.theme.as_str()) { s.theme = OWN.into(); }
        self.files.save_theme(&s.theme, css)?;
        self.set_settings(s)
    }

    pub fn settings(&self) -> Settings { self.settings.read().unwrap_or_else(PoisonError::into_inner).clone() }

    pub fn set_settings(&self, mut s: Settings) -> Result<()> {
        s.fit();
        self.files.save_settings(&s)?;
        *self.settings.write().unwrap_or_else(PoisonError::into_inner) = s;
        Ok(())
    }

    /// The file `which`, made when there is none, to be changed by hand. A built-in
    /// profile or theme does not change: one of the user's is made from it (`theme`:
    /// the colours in use).
    pub fn file_to_edit(&self, which: ConfigFile, theme: &str) -> Result<PathBuf> {
        let dir = &self.files.0;
        match which {
            ConfigFile::Settings => { self.set_settings(self.settings())?; Ok(dir.join("settings.yaml")) }
            ConfigFile::Accounts => { self.files.save_accounts(&self.accounts())?; Ok(dir.join("accounts.yaml")) }
            ConfigFile::Keybindings => {
                if PRESETS.contains(&self.settings().keybindings.as_str()) { self.set_keybindings(&self.files.keybindings(&self.settings().keybindings))?; }
                Ok(dir.join("keybindings").join(format!("{}.yaml", self.settings().keybindings)))
            }
            ConfigFile::Theme => {
                if THEMES.contains(&self.settings().theme.as_str()) { self.set_theme(theme)?; }
                Ok(dir.join("themes").join(format!("{}.css", self.settings().theme)))
            }
        }
    }

    /// The files read again, changed by hand meanwhile; one that can't be read
    /// is told and changes nothing. Whether anything did.
    pub fn reload(&self) -> Result<bool> {
        let (settings, wrong) = self.files.settings();
        if let Some(wrong) = wrong { return Err(Error::Storage(format!("settings.yaml : {wrong}"))); }
        let accounts = self.files.accounts()?;
        for gone in self.accounts().iter().filter(|a| !accounts.iter().any(|b| b.name == a.name)) { self.store.remove_account(&gone.name)?; }
        let same = settings == self.settings() && accounts == self.accounts();
        *self.settings.write().unwrap_or_else(PoisonError::into_inner) = settings;
        *self.accounts.write().unwrap_or_else(PoisonError::into_inner) = accounts;
        Ok(!same)
    }

    pub fn accounts(&self) -> Vec<Account> { self.accounts.read().unwrap_or_else(PoisonError::into_inner).clone() }

    /// The accounts with an inbox of their own.
    pub fn mailboxes(&self) -> Vec<Account> { mailboxes(&self.accounts()).cloned().collect() }

    fn account(&self, name: &str) -> Result<Account> { self.accounts().into_iter().find(|a| a.name == name).ok_or(Error::NotFound) }

    /// The account of `email`, its servers looked for.
    pub fn suggest(&self, email: &str) -> Suggestion { crate::discover::suggest(&*self.network, email) }

    /// An account added, or changed when `was` names one. The connection is
    /// tried first. An empty password keeps the one known.
    pub fn save_account(&self, was: Option<&str>, account: Account, password: &str) -> Result<()> {
        let mut all = self.accounts();
        let at = all.iter().position(|a| Some(a.name.as_str()) == was).unwrap_or(all.len());
        all.retain(|a| Some(a.name.as_str()) != was);
        // Renamed: the accounts whose mails arrive here follow
        if let Some(was) = was { for a in all.iter_mut().filter(|a| a.inbox_of == was) { a.inbox_of.clone_from(&account.name); } }
        account.check(&all).map_err(Error::Config)?;
        let password = match (password, was) { ("", Some(was)) => self.secrets.get(was)?, ("", None) => return Err(Error::NoPassword), (p, _) => p.to_string() };
        if account.only_sends() { self.network.check_sending(&account, &password)?; } else { self.network.server(&account, &password)?; }
        self.secrets.set(&account.name, &password)?;
        // Another mailbox, or another name: its mails are downloaded again
        if let Some(old) = was.and_then(|w| self.account(w).ok()) && (&old.name, &old.imap, old.login(), &old.inbox_of) != (&account.name, &account.imap, account.login(), &account.inbox_of) {
            self.store.remove_account(&old.name)?;
            if old.name != account.name { self.secrets.delete(&old.name)?; }
        }
        // At the same place: its colour comes from it
        all.insert(at, account);
        self.set_accounts(all)
    }

    /// The account out of the program; its mails stay on its server.
    pub fn remove_account(&self, name: &str) -> Result<()> {
        let mut all = self.accounts();
        if all.iter().any(|a| a.inbox_of == name) { return Err(Error::Config("account_inbox_used")); }
        all.retain(|a| a.name != name);
        self.set_accounts(all)?;
        self.store.remove_account(name)?;
        self.secrets.delete(name)
    }

    fn set_accounts(&self, all: Vec<Account>) -> Result<()> {
        self.files.save_accounts(&all)?;
        *self.accounts.write().unwrap_or_else(PoisonError::into_inner) = all;
        self.tell(Event::Changed);
        Ok(())
    }

    fn connect(&self, account: &str) -> Result<Box<dyn Server>> {
        self.network.server(&self.account(account)?, &self.secrets.get(account)?)
    }

    // Mails shown

    pub fn folders(&self) -> Result<Vec<mince_core::mail::Folder>> { self.store.folders() }

    /// The mails of `source`, the latest first; the drafts are files, see `drafts`.
    pub fn mails(&self, source: &Source) -> Result<Vec<Envelope>> {
        match source {
            Source::None | Source::Drafts => Ok(vec![]),
            Source::Inboxes => self.store.inboxes(LIMIT),
            Source::Starred => self.store.starred(LIMIT),
            Source::Folder { account, name } => self.store.list(account, name, LIMIT),
            Source::Search(query) => self.store.search(&Query::parse(query), LIMIT),
        }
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

    // Writing

    pub fn synced(&self) -> Synced { Synced(self.paths.synced(&self.settings())) }

    /// A new mail from `account` (the first one when there is none such).
    pub fn new_draft(&self, account: &str) -> Result<Draft> { self.started(account, Draft::new) }

    pub fn reply(&self, mail: &Mail, all: bool, quoted: &Quoted) -> Result<Draft> {
        let accounts = self.accounts();
        let mine: Vec<String> = accounts.iter().map(|a| a.email.clone()).collect();
        self.started(&answering(&accounts, &mail.envelope), |start| Draft::reply(start, mail, all, &mine, quoted))
    }

    /// `mail` sent on to someone else, its attachments with it.
    pub fn forward(&self, mail: &Mail, header: &str) -> Result<Draft> {
        let mut draft = self.started(&answering(&self.accounts(), &mail.envelope), |start| Draft::forward(start, mail, header))?;
        if !mail.attachments.is_empty() {
            let dir = self.paths.cache.join("forwarded").join(chrono::Utc::now().format("%Y%m%d%H%M%S%6f").to_string());
            draft.attachments = self.save_attachments(&mail.envelope.id, None, &dir)?.iter().map(|p| p.display().to_string()).collect();
        }
        Ok(draft)
    }

    fn started(&self, account: &str, make: impl FnOnce(Start) -> Draft) -> Result<Draft> {
        let accounts = self.accounts();
        let a = accounts.iter().find(|a| a.name == account).or(accounts.first()).ok_or(Error::Config("error_no_account"))?;
        let s = self.settings();
        Ok(make(Start { account: &a.name, format: s.format, html: s.send_html, signature: &self.synced().signature(&a.signature) }))
    }

    pub fn drafts(&self) -> Vec<Saved> { self.synced().drafts() }

    pub fn save_draft(&self, file: Option<&str>, draft: &Draft) -> Result<String> { self.synced().save_draft(file, draft) }

    pub fn delete_draft(&self, file: &str) -> Result<()> { self.synced().delete_draft(file) }

    /// `draft` sent, after the time the settings leave to take it back: false when it
    /// was. Its file is removed once it has left. What could not be done after that
    /// (the copy in the sent folder…) is told by an event: sending it again would be worse.
    pub fn send(&self, file: Option<&str>, draft: &Draft) -> Result<bool> {
        let account = self.account(&draft.account)?;
        let message = smtp::message(draft, &account)?;
        let ticket = self.outbox.enter();
        self.remember(acts::Step::Sending(ticket));
        if !self.outbox.wait(ticket, std::time::Duration::from_secs(self.settings().undo_send_seconds.into())) { return Ok(false); }
        let sent = self.deliver(file, draft, &account, &message);
        self.outbox.left(sent.is_ok());
        sent.map(|()| true)
    }

    /// The mails about to leave sent now, before the program ends; false when one could not.
    pub fn finish_sending(&self) -> bool { self.outbox.flush() }

    fn deliver(&self, file: Option<&str>, draft: &Draft, account: &Account, message: &lettre::Message) -> Result<()> {
        self.network.send(account, &self.secrets.get(&account.name)?, message)?;
        let raw = message.formatted();
        let id = parse::envelope(MailId::default(), Default::default(), &raw).message_id;
        let after = [
            self.synced().keep_sent(draft, &id),
            file.map_or(Ok(()), |f| self.delete_draft(f)),
            self.file_sent(account, draft, &raw),
        ];
        for e in after.into_iter().filter_map(std::result::Result::err) { self.tell(Event::Failed(account.name.clone(), e)); }
        self.tell(Event::Changed);
        Ok(())
    }

    /// The copy in the sent folder of the server, and the mail answered marked so.
    fn file_sent(&self, account: &Account, draft: &Draft, raw: &[u8]) -> Result<()> {
        let inbox = if account.only_sends() { self.account(&account.inbox_of)? } else { account.clone() };
        // Sent through another server, that of the inbox knows nothing of it
        let kept = inbox.server_keeps_sent && (&inbox.smtp, inbox.login()) == (&account.smtp, account.login());
        let mut server = self.connect(&inbox.name)?;
        if let Some(sent) = self.store.folder_of(&inbox.name, FolderKind::Sent)? {
            if !kept { server.append(&sent, raw)?; }
            sync::folder(&mut *server, &self.store, &inbox.name, &sent, &|| ())?;
        }
        let Some(answered) = draft.references.last() else { return Ok(()) };
        let probe = Envelope { id: MailId { account: inbox.name.clone(), ..MailId::default() }, message_id: answered.clone(), ..Envelope::default() };
        if let Some(e) = self.store.conversation(&probe)?.into_iter().find(|e| e.message_id == *answered && !e.flags.answered) {
            server.set_flag(&e.id.folder, &[e.id.uid], Flag::Answered, true)?;
            self.store.mark(&e.id, Flag::Answered, true)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
