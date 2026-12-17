//! The folders of the user, which are the tags: made, renamed, deleted.

use super::acts::{Part, Step, Trace, Work};
use super::{Engine, Event};
use crate::{sync, Error, Result};
use mince_core::folders::{own_name, parent};
use mince_core::mail::{short, Folder, MailId};
use mince_core::wire::Action;

/// Whether servers take `name`: some signs mean something else to them.
pub(super) fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name.chars().any(|c| c.is_control() || "%*\\\"".contains(c)) { Err(Error::Config("error_tag_name")) } else { Ok(()) }
}

/// The folder `name`, only when it is the user's own, and all those of its account.
fn own(work: &Work, name: &str) -> Result<(Folder, String, Vec<Folder>)> {
    let all = work.folders()?;
    let f = all.iter().find(|f| f.name == name).cloned().ok_or(Error::NotFound)?;
    let tag = f.tag().ok_or(Error::Config("error_folder_fixed"))?.to_string();
    Ok((f, tag, all))
}

impl Engine {
    fn work<'a>(&'a self, account: &str, trace: &'a mut Trace) -> Result<Work<'a>> { Ok(Work { engine: self, server: self.connect(account)?, account: account.into(), trace }) }

    /// What is to be undone changed, once its folder is.
    fn rewrite(&self, account: &str, new: impl Fn(&mut Part)) {
        for step in self.steps().iter_mut() {
            if let Step::Mails(parts) = step { parts.iter_mut().filter(|(ids, _)| ids.iter().any(|i| i.account == account)).for_each(&new); }
        }
    }

    /// A folder made; `Clients/Dupont`: in `Clients`.
    pub fn create_folder(&self, account: &str, name: &str) -> Result<()> {
        self.work(account, &mut Trace::default())?.folder_for(name.trim())?;
        self.tell(Event::Changed);
        Ok(())
    }

    /// The folder `name` called `new`, where it is; its name for the server then.
    pub fn rename_folder(&self, account: &str, name: &str, new: &str) -> Result<String> {
        let mut trace = Trace::default();
        let mut work = self.work(account, &mut trace)?;
        let (f, tag, all) = own(&work, name)?;
        let (was, new) = (short(own_name(&all, &f)), new.trim());
        check_name(new)?;
        if new == was { return Ok(f.name); }
        let before = f.name.strip_suffix(&utf7_imap::encode_utf7_imap(was.into())).ok_or(Error::NotFound)?;
        let to = format!("{before}{}", utf7_imap::encode_utf7_imap(new.into()));
        if all.iter().any(|f| f.name == to) { return Err(Error::Config("error_folder_exists")); }
        work.server.rename(name, &to)?;
        // Its mails are not downloaded again
        self.store.rename_folder(account, name, &to)?;
        sync::folders(&mut *work.server, &self.store, account)?;
        let now = work.folders()?.into_iter().find(|f| f.name == to).and_then(|f| f.tag().map(String::from));
        self.rewrite(account, |(ids, action)| {
            for id in ids.iter_mut() { if let Some(rest) = id.folder.strip_prefix(name).filter(|r| r.is_empty() || r.starts_with(['/', '.'])) { id.folder = format!("{to}{rest}"); } }
            match action {
                Action::Move(folder) if folder == name => *folder = to.clone(),
                Action::Tag(t, _) if *t == tag => if let Some(now) = &now { *t = now.clone(); },
                _ => {}
            }
        });
        self.tell(Event::Changed);
        Ok(to)
    }

    /// The folder deleted; its mails that are nowhere else go to the archive first.
    pub fn delete_folder(&self, account: &str, name: &str) -> Result<()> {
        let mut trace = Trace::default();
        let done = self.emptied_and_deleted(account, name, &mut trace);
        if !trace.back.is_empty() { self.remember(Step::Mails(trace.back)); }
        if let Ok(tag) = &done {
            // To undo, a mail can not be moved there any more: the tag is made again
            self.rewrite(account, |(_, action)| if matches!(action, Action::Move(f) if f == name) { *action = Action::Tag(tag.clone(), true); });
        }
        self.tell(Event::Changed);
        done.map(|_| ())
    }

    fn emptied_and_deleted(&self, account: &str, name: &str, trace: &mut Trace) -> Result<String> {
        let mut work = self.work(account, trace)?;
        let (f, tag, all) = own(&work, name)?;
        if all.iter().any(|o| parent(&all, o) == Some(&f)) { return Err(Error::Config("error_folder_has_others")); }
        sync::folder(&mut *work.server, &self.store, account, name, &|| ())?;
        let ids: Vec<MailId> = self.store.known(account, name)?.into_iter().map(|(uid, _)| MailId { account: account.into(), folder: name.into(), uid }).collect();
        work.untag(name, &ids, &tag)?;
        // Deleting a folder erases what is in it: the server has the last word
        if !work.server.state(name)?.flags.is_empty() { return Err(Error::Config("error_folder_not_empty")); }
        work.server.remove(name)?;
        sync::folders(&mut *work.server, &self.store, account)?;
        Ok(tag)
    }
}
