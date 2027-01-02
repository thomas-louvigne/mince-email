//! The rules of the user: followed by the mails that arrive in the inboxes, or by those of a
//! folder when asked.

use super::acts::{rename, Part, Step, Trace};
use super::*;
use mince_core::query::Query;
use mince_core::rules::{self, Rule};
use mince_core::wire::Action;

/// What the rules did.
#[derive(Default)]
struct Done {
    /// How many mails followed one.
    count: usize,
    /// What undoes it.
    back: Vec<Part>,
    /// What a server refused: the rest is done.
    refused: Option<Error>,
}

/// Whether the same may work later: the mails wait for it.
fn may_pass(e: &Error) -> bool { !matches!(e, Error::Server(_) | Error::Config(_) | Error::NotFound) }

impl Engine {
    fn rules(&self) -> Result<Vec<Rule>> { rules::read(&read(&self.file(ConfigFile::Rules))?).map_err(|e| Error::Storage(format!("rules.yaml : {e}"))) }

    /// The mails that arrived in the inbox of `account` sorted by the rules; whether any followed
    /// one. Those the network left, or that came while the file is wrong, wait for the next time.
    pub(super) fn rule_arrivals(&self, account: &str) -> bool {
        let sort = || -> Result<Done> {
            let Some(inbox) = self.store.folder_of(account, FolderKind::Inbox)? else { return Ok(Done::default()) };
            let mails = self.store.arrivals(account, &inbox)?;
            if mails.is_empty() { return Ok(Done::default()); }
            let mut done = Done::default();
            let followed = self.follow_rules(&self.rules()?, account, &inbox, &mails, true, &mut done);
            if done.count > 0 { self.tell(Event::Changed); }
            followed?;
            self.store.seen_by_rules(&mails)?;
            Ok(done)
        };
        match sort() {
            Ok(done) => { if let Some(e) = done.refused { self.tell(Event::Failed(account.into(), e)); } done.count > 0 }
            // Some may be sorted already
            Err(e) => { self.tell(Event::Failed(account.into(), e)); true }
        }
    }

    /// The rules followed now by every mail of `folder`: how many did, and whether it can be undone.
    pub fn apply_rules(&self, account: &str, folder: &str) -> Result<(usize, bool)> {
        // In a tag, a mail archived would lose it; in the trash, one deleted would be for good
        let sorted = self.folders()?.into_iter().any(|f| f.account == account && f.name == folder && rules::sorts(f.kind));
        if !sorted { return Err(Error::Config("error_rules_folder")); }
        let rules = self.rules()?;
        let turn = self.turn(account);
        let _one = turn.lock().unwrap_or_else(PoisonError::into_inner);
        let mails: Vec<MailId> = self.store.list(account, folder, i32::MAX as usize)?.into_iter().map(|e| e.id).collect();
        let mut done = Done::default();
        let followed = self.follow_rules(&rules, account, folder, &mails, false, &mut done);
        let undoable = !done.back.is_empty();
        if undoable { self.remember(Step::Mails(done.back)); }
        self.tell(Event::Changed);
        followed?;
        done.refused.map_or(Ok((done.count, undoable)), Err)
    }

    /// `mails`, all of `folder`, made to follow `rules`; an error is one that may pass.
    fn follow_rules(&self, rules: &[Rule], account: &str, folder: &str, mails: &[MailId], arrived: bool, done: &mut Done) -> Result<()> {
        let mut found = vec![];
        for rule in rules {
            let mut uids = HashSet::new();
            if rule.enabled { for w in &rule.when { uids.extend(self.store.matching(&Query::parse(w), account, folder, arrived)?); } }
            found.push(uids);
        }
        // The same thing is done to all its mails at once
        let mut parts: Vec<(Action, Vec<MailId>)> = vec![];
        for id in mails {
            let acts = rules::plan(rules, |i| found[i].contains(&id.uid));
            if !acts.is_empty() { done.count += 1; }
            for act in acts {
                match parts.iter_mut().find(|(a, _)| *a == act) { Some((_, ids)) => ids.push(id.clone()), None => parts.push((act, vec![id.clone()])) }
            }
        }
        // They leave their folder last
        parts.sort_by_key(|(a, _)| a.takes_away());
        let mut stuck: HashSet<MailId> = HashSet::new();
        for (act, mut ids) in parts {
            // One that could not get its tag stays where it is
            ids.retain(|id| !stuck.contains(id));
            if ids.is_empty() { continue; }
            let mut trace = Trace::default();
            let result = self.named_folder(account, act).and_then(|act| self.perform(&ids, &act, &mut trace));
            // Undone from the last to the first, the mails found where the last one put them
            rename(&mut done.back, &trace.moved);
            done.back.splice(0..0, trace.back);
            match result {
                // Another program took them away meanwhile
                Ok(()) | Err(Error::NotFound) => {}
                Err(e) if may_pass(&e) => return Err(e),
                Err(e) => { stuck.extend(ids); done.refused.get_or_insert(e); }
            }
        }
        Ok(())
    }

    /// The folder a rule names, made if there is none, by the name the server knows.
    fn named_folder(&self, account: &str, act: Action) -> Result<Action> {
        let Action::Move(label) = act else { return Ok(act) };
        Ok(Action::Move(self.work(account, &mut Trace::default())?.folder_for(&label)?.name))
    }
}
