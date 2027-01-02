//! The accounts followed in the background: their inboxes watched, their other
//! folders looked at from time to time.

use super::{Engine, Event};
use crate::{sync, Result};
use mince_core::mail::{Envelope, FolderKind};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

/// The longest wait on an inbox: an account removed is noticed after it.
const WATCH: Duration = Duration::from_secs(5 * 60);
/// Waits after failures, longer and longer up to this.
const MAX_PAUSE: Duration = Duration::from_secs(5 * 60);

impl Engine {
    /// What lets one synchronisation of `account` run at a time.
    pub(super) fn turn(&self, account: &str) -> Arc<Mutex<()>> { self.syncing.lock().unwrap_or_else(PoisonError::into_inner).entry(account.into()).or_default().clone() }

    /// Every account and the contacts synchronised now, those that fail told by an event.
    pub fn sync_all(&self) {
        // A server that does not answer keeps nobody waiting
        std::thread::scope(|s| {
            for a in self.mailboxes() { s.spawn(move || self.sync(&a.name)); }
            self.sync_contacts_told();
        });
    }

    /// An account synchronised; a failure is told by an event.
    pub fn sync(&self, account: &str) {
        let turn = self.turn(account);
        let _one = turn.lock().unwrap_or_else(PoisonError::into_inner);
        self.tell(Event::Syncing(account.into(), true));
        match self.sync_folders(account, None) {
            Ok(new) if !new.is_empty() => self.tell(Event::New(new)),
            Ok(_) => {}
            Err(e) => self.tell(Event::Failed(account.into(), e)),
        }
        if let Err(e) = self.update_recent() { self.tell(Event::Failed(account.into(), e)); }
        self.tell(Event::Syncing(account.into(), false));
    }

    /// The folders of `account` (only that of `kind`) brought up to date; the new mails of its inbox.
    fn sync_folders(&self, account: &str, only: Option<FolderKind>) -> Result<Vec<Envelope>> {
        let mut server = self.connect(account)?;
        let (mut new, mut received) = (vec![], vec![]);
        let mut arrived = vec![];
        let mut failed = None;
        for f in sync::folders(&mut *server, &self.store, account)?.into_iter().filter(|f| only.is_none_or(|k| f.kind == k)) {
            match sync::folder(&mut *server, &self.store, account, &f.name, &|| self.tell(Event::Changed)) {
                Ok(found) => {
                    if matches!(f.kind, FolderKind::Inbox | FolderKind::Sent | FolderKind::Junk) { arrived.extend(found.iter().cloned()); }
                    if f.kind == FolderKind::Inbox { received.clone_from(&found); new = found.into_iter().filter(|e| !e.flags.seen).collect(); }
                }
                // One folder refused does not stop the others
                Err(e @ crate::Error::Server(_)) => failed = Some(e),
                Err(e) => return Err(e),
            }
        }
        drop(server);
        match self.follow_first(&arrived) {
            Ok(freed) => { received.extend(freed.iter().cloned()); new.extend(freed.into_iter().filter(|e| !e.flags.seen)); }
            Err(e) => { failed.get_or_insert(e); }
        }
        self.collect_senders(&received);
        // Those a rule moved or marked read are not told
        if self.rule_arrivals(account) { new.retain(|e| self.store.envelope(&e.id).ok().flatten().is_some_and(|e| !e.flags.seen)); }
        match failed { Some(e) if new.is_empty() => Err(e), _ => Ok(new) }
    }

    /// The files of the recent mails, as the settings ask.
    pub fn update_recent(&self) -> Result<()> {
        let _one = self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        let s = self.settings();
        self.synced().update_recent(&self.store, s.recent_days, s.recent_format, chrono::Utc::now().timestamp())
    }

    /// `account` followed in the background until it is removed or the program
    /// ends. Already followed (it was changed), it is only synchronised.
    pub fn watch(self: &Arc<Self>, account: &str) {
        // It only sends: nothing to follow
        if !self.mailboxes().iter().any(|a| a.name == account) { return; }
        let first = self.watched.lock().unwrap_or_else(PoisonError::into_inner).insert(account.into());
        let (engine, account) = (Arc::downgrade(self), account.to_string());
        std::thread::spawn(move || if first { follow(&engine, &account) } else if let Some(e) = engine.upgrade() { e.sync(&account) });
    }

    /// Whether `account` is still to be followed; if not, it may be again later.
    fn still_watched(&self, account: &str) -> bool {
        let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        let there = self.mailboxes().iter().any(|a| a.name == account);
        if !there { watched.remove(account); }
        there
    }
}

fn follow(engine: &Weak<Engine>, account: &str) {
    let mut pause = Duration::from_secs(5);
    let mut full: Option<Instant> = None;
    while let Some(e) = engine.upgrade().filter(|e| e.still_watched(account)) {
        let every = Duration::from_secs(u64::from(e.settings().sync_minutes) * 60);
        if full.is_none_or(|at| at.elapsed() >= every) {
            e.sync(account);
            full = Some(Instant::now());
        }
        match e.watch_inbox(account, every.min(WATCH)) {
            Ok(()) => pause = Duration::from_secs(5),
            // The account was removed meanwhile
            Err(_) if !e.still_watched(account) => return,
            Err(_) => {
                drop(e);
                std::thread::sleep(pause);
                pause = (pause * 2).min(MAX_PAUSE);
            }
        }
    }
}

impl Engine {
    /// Wait for a change of the inbox, then bring it up to date.
    fn watch_inbox(&self, account: &str, timeout: Duration) -> Result<()> {
        let Some(inbox) = self.store.folder_of(account, FolderKind::Inbox)? else { return Err(crate::Error::NotFound) };
        self.connect(account)?.wait(&inbox, timeout)?;
        let turn = self.turn(account);
        let _one = turn.lock().unwrap_or_else(PoisonError::into_inner);
        let new = self.sync_folders(account, Some(FolderKind::Inbox))?;
        if !new.is_empty() {
            self.update_recent()?;
            self.tell(Event::New(new));
        }
        Ok(())
    }
}
