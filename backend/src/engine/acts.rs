//! What is done to the mails, and undone. A tag is a folder: a mail that has it is
//! also in this folder, as a copy.

use super::{Engine, Event};
use super::folders::check_name;
use crate::server::{Flag, Server};
use crate::store::Copy;
use crate::{sync, Error, Result};
use mince_core::folders::{own_name, parent as within};
use mince_core::mail::{short, tag, Envelope, Folder, FolderKind, MailId};
use mince_core::wire::{Action, Undone};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// An action on some mails.
pub(super) type Part = (Vec<MailId>, Action);

/// What undoes an action.
pub enum Step {
    /// These, one after the other.
    Mails(Vec<Part>),
    /// The mail of this ticket taken back.
    Sending(u64),
}

/// The actions that can be undone.
const KEPT: usize = 50;

#[derive(Default)]
pub struct History {
    steps: Mutex<Vec<Step>>,
    /// One undone at a time: each may move the mails of the next.
    undoing: Mutex<()>,
}

/// What an action leaves behind it.
#[derive(Default)]
pub(super) struct Trace {
    pub back: Vec<Part>,
    /// The mails that have another place, so another number.
    pub moved: Vec<(MailId, MailId)>,
}

pub(super) fn rename(parts: &mut [Part], moved: &[(MailId, MailId)]) {
    for id in parts.iter_mut().flat_map(|(ids, _)| ids) {
        if let Some((_, new)) = moved.iter().find(|(old, _)| old == id) { *id = new.clone(); }
    }
}

impl Engine {
    pub(super) fn steps(&self) -> MutexGuard<'_, Vec<Step>> { self.history.steps.lock().unwrap_or_else(PoisonError::into_inner) }

    pub(super) fn remember(&self, step: Step) {
        let mut steps = self.steps();
        steps.push(step);
        if steps.len() > KEPT { steps.remove(0); }
    }

    /// `action` done to the mails on their servers, then here. Whether it can be undone;
    /// after a failure, what was done before it can.
    pub fn act(&self, ids: &[MailId], action: &Action) -> Result<bool> {
        let mut trace = Trace::default();
        let done = self.perform(&self.with_answers(ids, action)?, action, &mut trace);
        let undoable = !trace.back.is_empty();
        if undoable { self.remember(Step::Mails(trace.back)); }
        self.tell(Event::Changed);
        done.map(|()| undoable)
    }

    /// The mail marked read because it was opened: nothing to undo.
    pub fn mark_read(&self, id: &MailId) -> Result<()> {
        self.perform(std::slice::from_ref(id), &Action::Seen(true), &mut Trace::default())?;
        self.tell(Event::Changed);
        Ok(())
    }

    /// Every mail of the folder marked read, or not, however many: how many changed, and whether
    /// it can be undone.
    pub fn mark_all(&self, account: &str, folder: &str, read: bool) -> Result<(usize, bool)> {
        let ids: Vec<MailId> = self.store.list(account, folder, i32::MAX as usize)?.into_iter().filter(|e| e.flags.seen != read).map(|e| e.id).collect();
        if ids.is_empty() { return Ok((0, false)); }
        Ok((ids.len(), self.act(&ids, &Action::Seen(read))?))
    }

    /// The last action undone, none when there is nothing left to undo.
    pub fn undo(&self) -> Result<Option<Undone>> {
        let _one = self.history.undoing.lock().unwrap_or_else(PoisonError::into_inner);
        if self.store.renumbered() { self.steps().retain(|s| matches!(s, Step::Sending(_))); }
        loop {
            let step = self.steps().pop();
            match step {
                None => return Ok(None),
                Some(Step::Sending(ticket)) => if self.outbox.take_back(ticket) { return Ok(Some(Undone { key: "send_undone".into(), mails: vec![] })); },
                Some(Step::Mails(mut parts)) => {
                    let mut back: Vec<Part> = vec![];
                    while !parts.is_empty() {
                        let mut trace = Trace::default();
                        match self.perform(&parts[0].0, &parts[0].1, &mut trace) {
                            // What is no longer there can't come back
                            done @ (Ok(()) | Err(Error::NotFound)) => {
                                let part = parts.remove(0);
                                if done.is_ok() { back.push(part); }
                                rename(&mut back, &trace.moved);
                                rename(&mut parts, &trace.moved);
                            }
                            Err(e) => {
                                rename(&mut parts, &trace.moved);
                                self.remember(Step::Mails(parts));
                                self.tell(Event::Changed);
                                return Err(e);
                            }
                        }
                    }
                    self.tell(Event::Changed);
                    return Ok(Some(Undone { key: "undone".into(), mails: back.into_iter().flat_map(|(ids, _)| ids).collect() }));
                }
            }
        }
    }

    /// Whether the numbers known of `folder` are still those of the server: else they may
    /// be those of other mails, and nothing is done to them.
    pub(super) fn same_numbers(&self, server: &mut dyn Server, account: &str, folder: &str) -> Result<()> {
        let validity = server.validity(folder)?;
        if self.store.is_valid(account, folder, validity)? { Ok(()) } else { Err(Error::Config("error_folder_renumbered")) }
    }

    pub(super) fn perform(&self, ids: &[MailId], action: &Action, trace: &mut Trace) -> Result<()> {
        let mut places: BTreeMap<String, BTreeMap<String, Vec<Envelope>>> = BTreeMap::new();
        for id in ids {
            if let Some(e) = self.store.envelope(id)? { places.entry(id.account.clone()).or_default().entry(id.folder.clone()).or_default().push(e); }
        }
        if places.is_empty() { return Err(Error::NotFound); }
        let mut result = Ok(());
        // An account that fails does not stop the others
        for (account, folders) in places {
            let done = self.connect(&account).and_then(|server| {
                let mut work = Work { engine: self, server, account, trace: &mut *trace };
                folders.iter().try_for_each(|(folder, mails)| work.act(folder, mails, action))
            });
            if result.is_ok() { result = done; }
        }
        result
    }
}

/// An action on the mails of one account.
pub(super) struct Work<'a> { pub engine: &'a Engine, pub server: Box<dyn Server>, pub account: String, pub trace: &'a mut Trace }

fn ids(mails: &[Envelope]) -> Vec<MailId> { mails.iter().map(|e| e.id.clone()).collect() }

fn uids(ids: &[MailId]) -> Vec<u32> { ids.iter().map(|i| i.uid).collect() }

fn by_folder(ids: Vec<MailId>) -> BTreeMap<String, Vec<MailId>> {
    ids.into_iter().fold(BTreeMap::new(), |mut all, id| { all.entry(id.folder.clone()).or_insert_with(Vec::new).push(id); all })
}

impl Work<'_> {
    fn act(&mut self, folder: &str, mails: &[Envelope], action: &Action) -> Result<()> {
        match action {
            Action::Seen(on) => self.flag(mails.iter().filter(|e| e.flags.seen != *on), Flag::Seen, *on),
            Action::Star(on) => self.flag(mails.iter().filter(|e| e.flags.starred != *on), Flag::Starred, *on),
            Action::Delete => self.delete(folder, &ids(mails)),
            Action::Archive => self.archive(folder, &ids(mails)),
            Action::Move(to) => self.file(folder, &ids(mails), to),
            Action::Spam => {
                let junk = self.folder_of(FolderKind::Junk)?.ok_or(Error::Config("error_no_junk"))?;
                self.send_to(folder, &ids(mails), &junk).map(|_| ())
            }
            Action::NotSpam => {
                if self.kind(folder)? != Some(FolderKind::Junk) { return Err(Error::Config("error_not_in_spam")); }
                let inbox = self.folder_of(FolderKind::Inbox)?.ok_or(Error::NotFound)?;
                self.send_to(folder, &ids(mails), &inbox).map(|_| ())
            }
            Action::Tag(name, true) => self.tag(folder, &ids(mails), name.trim()),
            Action::Tag(name, false) => self.untag(folder, &ids(mails), name.trim()),
        }
    }

    fn same_numbers(&mut self, folder: &str) -> Result<()> { self.engine.same_numbers(&mut *self.server, &self.account, folder) }

    fn undone_by(&mut self, ids: Vec<MailId>, action: Action) { if !ids.is_empty() { self.trace.back.push((ids, action)); } }

    fn folder_of(&self, kind: FolderKind) -> Result<Option<String>> { self.engine.store.folder_of(&self.account, kind) }

    pub fn folders(&self) -> Result<Vec<Folder>> { Ok(self.engine.store.folders()?.into_iter().filter(|f| f.account == self.account).collect()) }

    fn kind(&self, name: &str) -> Result<Option<FolderKind>> { Ok(self.folders()?.into_iter().find(|f| f.name == name).map(|f| f.kind)) }

    /// The mails `old` are now `new`, for what undoes the actions before.
    fn moved(&mut self, pairs: &[(MailId, MailId)]) {
        for step in self.engine.steps().iter_mut() { if let Step::Mails(parts) = step { rename(parts, pairs); } }
        self.trace.moved.extend_from_slice(pairs);
    }

    /// A flag of the mails and of their copies.
    fn flag<'e>(&mut self, mails: impl Iterator<Item = &'e Envelope>, flag: Flag, on: bool) -> Result<()> {
        let changed: Vec<MailId> = mails.map(|e| e.id.clone()).collect();
        let mut all = changed.clone();
        for id in &changed { all.extend(self.engine.store.copies(id)?.into_iter().map(|c| c.id)); }
        for (folder, ids) in by_folder(all) {
            self.same_numbers(&folder)?;
            self.server.set_flag(&folder, &uids(&ids), flag, on)?;
            for id in &ids { self.engine.store.mark(id, flag, on)?; }
        }
        self.undone_by(changed, if flag == Flag::Seen { Action::Seen(!on) } else { Action::Star(!on) });
        Ok(())
    }

    /// The user, or a rule, put these mails where they go: the rules leave them alone when they
    /// are back in the inbox. Said before they move: they may be seen there at once.
    fn settle(&self, ids: &[MailId]) -> Result<()> { ids.iter().try_for_each(|id| self.engine.store.settle(id)) }

    /// The mails moved; each with its new place, where it is found again.
    fn relocate(&mut self, folder: &str, ids: &[MailId], to: &str) -> Result<Vec<(MailId, MailId)>> {
        if folder == to || ids.is_empty() { return Ok(vec![]); }
        self.same_numbers(folder)?;
        let store = &self.engine.store;
        let prints = ids.iter().map(|id| Ok((id, store.print(id)?))).collect::<Result<Vec<_>>>()?;
        let (from, kind) = (self.kind(folder)?, self.kind(to)?);
        let spam = kind == Some(FolderKind::Junk);
        if [from, kind].contains(&Some(FolderKind::Inbox)) { self.settle(ids)?; }
        // Most servers learn from the move itself: one that refuses these flags is no failure
        if spam || from == Some(FolderKind::Junk) && kind != Some(FolderKind::Trash) { let _ = self.server.judge(folder, &uids(ids), spam); }
        self.server.move_to(folder, &uids(ids), to)?;
        for id in ids { store.remove(id)?; }
        sync::folder(&mut *self.server, store, &self.account, to, &|| ())?;
        let mut pairs = vec![];
        for (old, print) in prints {
            if let Some(p) = print && let Some(new) = store.find(&self.account, to, &p)? { pairs.push((old.clone(), new)); }
        }
        self.moved(&pairs);
        Ok(pairs)
    }

    /// The mails moved, which moving them back undoes.
    fn send_to(&mut self, folder: &str, ids: &[MailId], to: &str) -> Result<Vec<(MailId, MailId)>> {
        let pairs = self.relocate(folder, ids, to)?;
        self.undone_by(pairs.iter().map(|(_, new)| new.clone()).collect(), Action::Move(folder.into()));
        Ok(pairs)
    }

    /// Moved to `to`; a mail that is also there already only leaves `folder`.
    fn file(&mut self, folder: &str, ids: &[MailId], to: &str) -> Result<()> {
        let engine = self.engine;
        let copy = |id: &MailId| -> Result<Option<MailId>> { Ok(engine.store.copies(id)?.into_iter().map(|c| c.id).find(|c| c.folder == to)) };
        // Only a folder a mail can be put back in by its name
        let from = self.folders()?.into_iter().find(|f| f.name == folder && (matches!(f.kind, FolderKind::Inbox | FolderKind::Archive) || f.tag().is_some()));
        let Some(from) = from.filter(|f| f.name != to) else { return self.send_to(folder, ids, to).map(|_| ()) };
        // Another program may have erased the copy meanwhile: the server is asked
        for id in ids { if copy(id)?.is_some() { sync::folder(&mut *self.server, &engine.store, &self.account, to, &|| ())?; break; } }
        let (mut doubled, mut alone) = (vec![], vec![]);
        for id in ids { match copy(id)? { Some(c) => doubled.push((id.clone(), c)), None => alone.push(id.clone()) } }
        if !doubled.is_empty() {
            self.erase(folder, &doubled.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>())?;
            self.moved(&doubled);
            self.undone_by(doubled.into_iter().map(|(_, c)| c).collect(), Action::Tag(from.label, true));
        }
        self.send_to(folder, &alone, to).map(|_| ())
    }

    fn erase(&mut self, folder: &str, ids: &[MailId]) -> Result<()> {
        self.same_numbers(folder)?;
        self.server.delete(folder, &uids(ids))?;
        ids.iter().try_for_each(|id| self.engine.store.remove(id))
    }

    /// To the trash, out of the other folders where the mails were filed; for good from the trash.
    fn delete(&mut self, folder: &str, ids: &[MailId]) -> Result<()> {
        // Never for good when the trash is not known
        let trash = self.folder_of(FolderKind::Trash)?.ok_or(Error::Config("error_no_trash"))?;
        if folder == trash { return self.erase(folder, ids); }
        let copies = ids.iter().map(|id| Ok((id.clone(), self.engine.store.copies(id)?))).collect::<Result<Vec<_>>>()?;
        let pairs = self.send_to(folder, ids, &trash)?;
        // Only those seen in the trash
        let mut filed: BTreeMap<(String, String), (Vec<MailId>, Vec<MailId>)> = BTreeMap::new();
        for (old, copies) in copies {
            let Some((_, new)) = pairs.iter().find(|(o, _)| *o == old) else { continue };
            for c in copies.into_iter().filter(|c| matches!(c.kind, FolderKind::Inbox | FolderKind::Archive) || tag(c.kind, &c.label).is_some()) {
                let (there, kept) = filed.entry((c.id.folder.clone(), c.label)).or_default();
                there.push(c.id);
                kept.push(new.clone());
            }
        }
        for ((folder, label), (there, kept)) in filed {
            self.erase(&folder, &there)?;
            self.moved(&there.into_iter().zip(kept.iter().cloned()).collect::<Vec<_>>());
            self.undone_by(kept, Action::Tag(label, true));
        }
        Ok(())
    }

    /// Out of the inbox; a mail seen by one of its tags keeps it.
    fn archive(&mut self, folder: &str, ids: &[MailId]) -> Result<()> {
        let archive = self.folder_of(FolderKind::Archive)?.ok_or(Error::Config("error_no_archive"))?;
        let mut leaving = vec![];
        for id in ids {
            let inbox = self.engine.store.copies(id)?.into_iter().find(|c| c.kind == FolderKind::Inbox);
            leaving.push(inbox.map_or_else(|| id.clone(), |c| c.id));
        }
        if folder == archive { return Ok(()); }
        for (from, ids) in by_folder(leaving) { self.send_to(&from, &ids, &archive)?; }
        Ok(())
    }

    fn named(&self, name: &str) -> Result<Option<Folder>> { Ok(self.folders()?.into_iter().find(|f| f.tag() == Some(name) || f.label == name)) }

    /// The folder of the tag `name`, made if there is none. `Clients/Dupont`: in that of `Clients`.
    pub fn folder_for(&mut self, name: &str) -> Result<Folder> {
        if let Some(f) = self.named(name)? { return Ok(f); }
        let (parent, own) = match name.rsplit_once('/') { Some((p, own)) => (Some(self.folder_for(p.trim())?), own.trim()), None => (None, name) };
        // The server may part the names by another sign
        let folders = self.folders()?;
        if let Some(p) = &parent && let Some(f) = folders.iter().find(|f| within(&folders, f) == Some(p) && own_name(&folders, f) == own) { return Ok(f.clone()); }
        check_name(own, folders.first().and_then(|f| f.sign))?;
        // Some servers want every folder in the inbox
        let others: Vec<&Folder> = folders.iter().filter(|f| f.kind != FolderKind::Inbox).collect();
        let inside = others.first().filter(|_| parent.is_none() && others.iter().all(|f| short(&f.label) != f.label)).and_then(|f| f.label.get(..6)).unwrap_or_default();
        self.server.create(parent.as_ref().map(|p| p.name.as_str()), &utf7_imap::encode_utf7_imap(format!("{inside}{own}")))?;
        sync::folders(&mut *self.server, &self.engine.store, &self.account)?;
        let known: Vec<&str> = folders.iter().map(|f| f.name.as_str()).collect();
        self.folders()?.into_iter().find(|f| !known.contains(&f.name.as_str()) && f.label.ends_with(own)).ok_or(Error::NotFound)
    }

    fn tag(&mut self, folder: &str, ids: &[MailId], name: &str) -> Result<()> {
        let to = self.folder_for(name)?;
        if !matches!(to.kind, FolderKind::Inbox | FolderKind::Archive | FolderKind::Other) { return Err(Error::Config("error_tag_name")); }
        let mut new = vec![];
        for id in ids.iter().filter(|_| folder != to.name) { if !self.engine.store.copies(id)?.iter().any(|c| c.id.folder == to.name) { new.push(id.clone()); } }
        if new.is_empty() { return Ok(()); }
        self.same_numbers(folder)?;
        if to.kind == FolderKind::Inbox { self.settle(&new)?; }
        self.server.copy(folder, &uids(&new), &to.name)?;
        sync::folder(&mut *self.server, &self.engine.store, &self.account, &to.name, &|| ())?;
        self.undone_by(new, Action::Tag(to.label, false));
        Ok(())
    }

    /// The copy of the tag erased, if the mail is elsewhere; its only copy goes to the archive.
    pub fn untag(&mut self, folder: &str, ids: &[MailId], name: &str) -> Result<()> {
        let Some(from) = self.named(name)?.map(|f| f.name) else { return Ok(()) };
        let mut there = vec![];
        for id in ids { if folder == from { there.push(id.clone()); } else { there.extend(self.engine.store.copies(id)?.into_iter().map(|c| c.id).filter(|i| i.folder == from)); } }
        let others = |w: &Self, id: &MailId| -> Result<Vec<Copy>> { Ok(w.engine.store.copies(id)?.into_iter().filter(|c| c.id.folder != from && !matches!(c.kind, FolderKind::Trash | FolderKind::Junk | FolderKind::Drafts)).collect()) };
        // Another program may have erased the other copy meanwhile: the server is asked
        let mut seen = BTreeSet::new();
        for id in &there { seen.extend(others(self, id)?.into_iter().map(|c| c.id.folder)); }
        for f in seen { sync::folder(&mut *self.server, &self.engine.store, &self.account, &f, &|| ())?; }
        let (mut doubled, mut alone) = (vec![], vec![]);
        for id in there { match others(self, &id)?.into_iter().next() { Some(c) => doubled.push((id, c.id)), None => alone.push(id) } }
        if !doubled.is_empty() {
            self.erase(&from, &doubled.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>())?;
            self.moved(&doubled);
            self.undone_by(doubled.into_iter().map(|(_, other)| other).collect(), Action::Tag(name.into(), true));
        }
        if !alone.is_empty() {
            let to = self.folder_of(FolderKind::Archive)?.or(self.folder_of(FolderKind::Inbox)?).ok_or(Error::Config("error_no_archive"))?;
            self.send_to(&from, &alone, &to)?;
        }
        Ok(())
    }
}
