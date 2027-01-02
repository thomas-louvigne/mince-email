//! What is done to the mails: to the one of the cursor, or to those selected.
//! The list shows it at once; the server follows in the background.

use super::popup::{Choice, Command, Popup};
use super::state::{App, Entry, Focus, Source};
use mince_core::keybindings::display;
use mince_core::keybindings::MailAction;
use mince_core::line::marked;
use mince_core::list::{after, apply, behind, in_junk, emptied_by, in_trash, is_junk, is_trash, of_one_account, tag_choices};
use mince_core::folders::title;
use mince_core::mail::{Envelope, Folder, MailId};
use mince_core::rules::applied;
use mince_core::wire::Action;
use std::collections::HashSet;

impl App {
    /// Whether the list, so what is selected in it, is on the screen.
    fn list_shown(&self) -> bool { self.areas.iter().any(|(_, f)| *f == Focus::Mails) }

    /// The mails an action is done to: those selected while they are seen, else the conversation folded
    /// on the line of the cursor, else the mail that has the keyboard.
    pub fn targets(&self) -> Vec<Envelope> {
        if (self.focus == Focus::Mails || self.list_shown()) && !self.picked.is_empty() { return self.mails.iter().filter(|e| self.picked.contains(&e.id)).cloned().collect(); }
        let Some(e) = self.current() else { return vec![] };
        let of_line = self.focus != Focus::Thread && self.tabs.at() == 0 && self.selected().is_some_and(|s| s.id == e.id);
        if !of_line { return vec![e.clone()]; }
        behind(&self.mails, &self.rows, self.row_at..=self.row_at).into_iter().map(|i| self.mails[i].clone()).collect()
    }

    /// `action` shown at once, then done in the background.
    pub fn act(&mut self, ids: Vec<MailId>, action: Action) {
        if ids.is_empty() { return; }
        let set: HashSet<MailId> = ids.iter().cloned().collect();
        let next = after(&self.mails, &self.rows, self.row_at, &set);
        apply(&mut self.mails, &set, &action);
        self.fold();
        if let Some(next) = &next { self.select(next); }
        self.pending.push((set.clone(), action.clone()));
        let read_here = self.reading.as_ref().is_some_and(|r| set.contains(&r.mail.envelope.id));
        if action.takes_away() {
            self.picked.retain(|id| !set.contains(id));
            if read_here && self.tabs.at() > 0 { self.close_tab(); } else if read_here { self.read_next(next); }
            self.tabs.forget(|k| k.mail().is_none_or(|e| !set.contains(&e.id)));
        } else if let Some(r) = self.reading.as_mut().filter(|_| read_here) {
            let mut one = vec![std::mem::take(&mut r.mail.envelope)];
            apply(&mut one, &set, &action);
            r.mail.envelope = one.remove(0);
        }
        self.job({ let action = action.clone(); move |e| e.act(&ids, &action) }, move |app, done| {
            if let Some(at) = app.pending.iter().position(|(s, a)| *s == set && *a == action) { app.pending.remove(at); }
            match (done, action.told(set.len())) {
                (Err(e), _) => app.error(&e),
                (Ok(undoable), Some(key)) => app.say_undoable(&key, &[("count", &set.len().to_string())], undoable),
                _ => {}
            }
            app.refresh();
        });
    }

    /// In place of a mail that left, the next one; the keyboard stays where it was.
    fn read_next(&mut self, next: Option<MailId>) {
        let focus = self.focus;
        self.reading = None;
        if let Some(next) = next { self.read(&next); }
        if self.reading.is_none() || focus == Focus::Mails { self.focus = Focus::Mails; }
        if focus == Focus::Compose { self.focus = focus; }
    }

    /// A text, with the shortcut that undoes what it says.
    pub fn say_undoable(&mut self, key: &str, values: &[(&str, &str)], undoable: bool) {
        self.say_with(key, values);
        let Some(undo) = self.kb.of("undo_mail").first().filter(|_| undoable).map(|k| display(k)) else { return };
        self.status.0 += &format!("  ·  {}", self.texts.with("undo_with", &[("key", &undo)]));
        self.undoable = self.status.0.clone();
    }

    pub fn look_for_version(&mut self) {
        self.say("update_looking");
        self.job(|e| e.new_version(true), |app, found| match app.ok(found) {
            Some(Some(u)) => app.say_with("update_title", &[("version", &u.version)]),
            Some(None) => app.say_with("update_none", &[("version", env!("CARGO_PKG_VERSION"))]),
            None => {}
        });
    }

    pub fn undo(&mut self) {
        self.job(|e| e.undo(), |app, undone| {
            let undone = app.ok(undone);
            app.refresh();
            match undone {
                Some(Some(u)) => { app.say(&u.key); app.select_one_of(&u.mails); }
                Some(None) => app.say("nothing_to_undo"),
                None => {}
            }
        });
    }

    pub fn do_to_targets(&mut self, action: impl Fn(&[Envelope]) -> Action) {
        let mails = self.targets();
        self.act(mails.iter().map(|e| e.id.clone()).collect(), action(&mails));
    }

    pub fn folders(&self) -> impl Iterator<Item = &Folder> { self.entries.iter().filter_map(|e| if let Entry::Folder(f) = e { Some(f) } else { None }) }

    /// The mails deleted: asked first when it is for good.
    pub fn delete(&mut self) {
        let ids: Vec<MailId> = self.targets().into_iter().map(|e| e.id).collect();
        let folders: Vec<Folder> = self.folders().cloned().collect();
        if in_trash(&folders, &ids) { self.popup = Some(Popup::Confirm { text: self.t("delete_for_good"), then: Command::Act(ids, Action::Delete) }); } else { self.act(ids, Action::Delete); }
    }

    /// The mails out of the spam, the server told that they are not.
    pub fn not_spam(&mut self) {
        let mails = self.targets();
        let folders: Vec<Folder> = self.folders().cloned().collect();
        if in_junk(&folders, &mails) { self.act(mails.into_iter().map(|e| e.id).collect(), Action::NotSpam); } else { self.error_text("error_not_in_spam", ""); }
    }

    /// What empties the folder of the list: the spam or the trash.
    pub fn emptied_by(&self) -> Option<MailAction> { emptied_by(&self.folders().cloned().collect::<Vec<_>>(), &self.source) }

    /// Every mail of the spam folder `source` deleted, those not in view too: it can be undone.
    pub fn delete_all_spam(&mut self, source: &Source) {
        if !is_junk(&self.folders().cloned().collect::<Vec<_>>(), source) { return self.error_text("error_open_spam", ""); }
        let Some(ids) = self.all_of(source) else { return };
        if ids.is_empty() { self.say("no_spam"); } else { self.act(ids, Action::Delete); }
    }

    /// Every mail of the trash `source` deleted for good, once asked.
    pub fn empty_trash(&mut self, source: &Source) {
        if !is_trash(&self.folders().cloned().collect::<Vec<_>>(), source) { return self.error_text("error_open_trash", ""); }
        let Some(ids) = self.all_of(source) else { return };
        if ids.is_empty() { return self.say("trash_is_empty"); }
        let text = self.texts.with(if ids.len() == 1 { "trash_empty_one" } else { "trash_empty_many" }, &[("count", &ids.len().to_string())]);
        self.popup = Some(Popup::Confirm { text, then: Command::Act(ids, Action::Delete) });
    }

    /// Every mail of a folder marked read, or not, in the background.
    pub fn mark_all(&mut self, account: String, name: String, read: bool) {
        self.say("marking");
        self.job(move |e| e.mark_all(&account, &name, read), move |app, done| {
            app.refresh();
            if let Some((count, undoable)) = app.ok(done) { app.say_undoable(&marked(read, count), &[("count", &count.to_string())], undoable); }
        });
    }

    /// The rules followed by every mail of a folder, in the background.
    pub fn apply_rules(&mut self, account: String, name: String) {
        self.say("rules_applying");
        self.job(move |e| e.apply_rules(&account, &name), move |app, done| {
            app.refresh();
            if let Some((count, undoable)) = app.ok(done) { app.say_undoable(applied(count), &[("count", &count.to_string())], undoable); }
        });
    }

    /// The mails of the folder `source`, but those just taken out of it.
    fn all_of(&mut self, source: &Source) -> Option<Vec<MailId>> {
        let mails = self.engine.mails(source);
        let leaving = |id: &MailId| self.pending.iter().any(|(ids, a)| a.takes_away() && ids.contains(id));
        let ids = mails.map(|m| m.into_iter().map(|e| e.id).filter(|id| !leaving(id)).collect());
        self.ok(ids)
    }

    pub fn folder_title(&self, f: &Folder) -> String { title(&self.folders().cloned().collect::<Vec<_>>(), f, &f.label, |k| self.t(k)) }

    /// The folders the mails can go to: those of their account.
    pub fn choose_folder(&mut self) {
        let ids: Vec<MailId> = self.targets().into_iter().map(|e| e.id).collect();
        let Some(first) = ids.first() else { return };
        if !of_one_account(&ids) { return self.error_text("error_move_accounts", ""); }
        let items = self.folders().filter(|f| f.account == first.account && f.name != first.folder).map(|f| (self.folder_title(f), Command::Act(ids.clone(), Action::Move(f.name.clone())))).collect();
        self.popup = Some(Popup::Choose(Choice::new(&self.t("move_to"), items)));
    }

    /// The tags of the mails' accounts, to put or take away; a name typed is a new one.
    pub fn choose_tag(&mut self) {
        let mails = self.targets();
        if mails.is_empty() { return; }
        let ids: Vec<MailId> = mails.iter().map(|e| e.id.clone()).collect();
        let folders: Vec<Folder> = self.folders().cloned().collect();
        let items = tag_choices(&folders, &mails).into_iter().map(|(name, on)| (format!("{} {name}", if on { "✓" } else { " " }), Command::Act(ids.clone(), Action::Tag(name, !on)))).collect();
        self.popup = Some(Popup::Choose(Choice { new_tag: Some((self.t("tag_create"), ids)), ..Choice::new(&self.t("tag_title"), items) }));
    }

    // The selection

    /// The line of the cursor selected, or no longer; the cursor goes to the next one.
    pub fn pick(&mut self) {
        if self.source == Source::Drafts { return; }
        let ids: Vec<MailId> = behind(&self.mails, &self.rows, self.row_at..=self.row_at).into_iter().map(|i| self.mails[i].id.clone()).collect();
        if ids.iter().all(|i| self.picked.contains(i)) { self.picked.retain(|i| !ids.contains(i)); } else { self.picked.extend(ids); }
        self.focus = Focus::Mails;
        self.row_at = (self.row_at + 1).min(self.lines().saturating_sub(1));
    }

    /// Every mail of the list selected, or none when they all are.
    pub fn pick_all(&mut self) {
        self.focus = Focus::Mails;
        if self.picked.len() == self.mails.len() { self.picked.clear(); } else { self.picked = self.mails.iter().map(|e| e.id.clone()).collect(); }
    }
}
