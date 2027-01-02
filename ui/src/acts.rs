//! What is done to the mails: to the one of the cursor, or to those selected.
//! The list shows it at once; the server follows.

use crate::api::ask;
use crate::compose::{focus_now, focus_soon};
use crate::icons::icon;
use crate::popup::{Command, Popup};
use crate::state::{Answer, Ctx, Focus, Status};
use leptos::prelude::*;
use mince_core::keybindings::MailAction;
use mince_core::line::marked;
use mince_core::list::{after, apply, behind, in_junk, in_trash, is_junk, is_trash, of_one_account};
use mince_core::mail::{Envelope, MailId};
use mince_core::rules::applied;
use mince_core::wire::{Action, Source, Undone};
use mince_core::Frame;
use serde_json::json;
use std::collections::HashSet;
use std::ops::RangeInclusive;

/// How long the toast that can undo an action stays, in seconds.
const STAY: u32 = 10;

fn ids(mails: &[Envelope]) -> Vec<MailId> { mails.iter().map(|e| e.id.clone()).collect() }

impl Ctx {
    /// Whether the list, so what is selected in it, is on the screen.
    fn list_shown(&self) -> bool {
        self.tabs.with_untracked(|t| t.at()) == 0 && self.setup.with_untracked(|s| !s.settings.layout.hidden.contains(&Frame::Mails) && (s.settings.beside || self.opened.with_untracked(Option::is_none)))
    }

    /// The mails an action is done to: those selected while they are seen, else the conversation folded
    /// on the line of the cursor, else the mail that has the keyboard.
    pub fn targets(&self) -> Vec<Envelope> {
        let picked = self.picked.get_untracked();
        if !picked.is_empty() && !self.only_read.get_value() && (self.focus.get_untracked() == Focus::Mails || self.list_shown()) { return self.mails.with_untracked(|m| m.iter().filter(|e| picked.contains(&e.id)).cloned().collect()); }
        let Some(e) = self.current() else { return vec![] };
        let of_line = self.focus.get_untracked() != Focus::Thread && self.tabs.with_untracked(|t| t.at()) == 0 && self.selected().is_some_and(|s| s.id == e.id);
        if of_line { let at = self.row_at.get_untracked(); self.of_lines(at..=at) } else { vec![e] }
    }

    /// The mails `lines` stand for.
    fn of_lines(&self, lines: RangeInclusive<usize>) -> Vec<Envelope> {
        self.mails.with_untracked(|m| self.rows.with_untracked(|r| behind(m, r, lines).into_iter().filter_map(|i| m.get(i).cloned()).collect()))
    }

    /// The mails the mouse takes by the line `row`: all those selected when it is one of them.
    pub fn held_by(&self, row: usize) -> Vec<Envelope> {
        let line = self.of_lines(row..=row);
        self.picked.with_untracked(|p| if line.iter().any(|e| p.contains(&e.id)) { self.mails.with_untracked(|m| m.iter().filter(|e| p.contains(&e.id)).cloned().collect()) } else { line })
    }

    /// The mails out of the spam, the server told that they are not.
    pub fn not_spam(self) {
        let mails = self.targets();
        if self.folders.with_untracked(|f| in_junk(f, &mails)) { self.act(ids(&mails), Action::NotSpam); } else { self.fail_with("error_not_in_spam", ""); }
    }

    /// Whether the mail is about to be gone, the server not having said so yet.
    pub fn leaving(&self, id: &MailId) -> bool { self.pending.with_value(|p| p.iter().any(|(ids, a)| a.takes_away() && ids.contains(id))) }

    /// `action` shown at once, then done.
    pub fn act(self, ids: Vec<MailId>, action: Action) {
        if ids.is_empty() { return; }
        let set: HashSet<MailId> = ids.iter().cloned().collect();
        let next = self.mails.with_untracked(|m| self.rows.with_untracked(|r| after(m, r, self.row_at.get_untracked(), &set)));
        self.pending.update_value(|p| p.push((set.clone(), action.clone())));
        self.mails.update(|m| apply(m, &set, &action));
        if let Some(id) = &next { self.put_cursor(id); }
        let read_here = self.opened.with_untracked(|o| o.as_ref().is_some_and(|o| set.contains(&o.mail.envelope.id)));
        if action.takes_away() {
            self.picked.update(|p| p.retain(|id| !set.contains(id)));
            let tab = self.tabs.with_untracked(|t| t.at());
            if read_here && tab > 0 { self.run(self.close_tab(tab)); } else if read_here { self.read_next(next); }
            self.tabs.update(|t| t.forget(|o| !set.contains(&o.mail.envelope.id)));
        } else if read_here {
            self.opened.update(|o| if let Some(o) = o {
                let mut one = vec![std::mem::take(&mut o.mail.envelope)];
                apply(&mut one, &set, &action);
                o.mail.envelope = one.remove(0);
            });
        }
        self.run(async move {
            let done = ask::<bool>("act", json!({ "ids": ids, "action": action })).await;
            self.pending.update_value(|p| if let Some(at) = p.iter().position(|(s, a)| *s == set && *a == action) { p.remove(at); });
            let shown = self.refresh().await;
            let undoable = done?;
            if let Some(key) = action.told(ids.len()) {
                let text = self.with_values(&key, &[("count", &ids.len().to_string())]);
                if undoable { self.say_undoable(text, STAY); } else { self.say(text); }
            }
            shown
        });
    }

    /// In place of a mail that left, the next one; the keyboard stays where it was.
    fn read_next(self, next: Option<MailId>) {
        match next {
            Some(id) => self.run(self.load(id, false)),
            None => {
                self.opened.set(None);
                if self.focus.get_untracked() != Focus::Compose { self.focus.set(Focus::Mails); focus_soon(".mails"); }
            }
        }
    }

    /// Said with a button that undoes it, for `seconds`.
    pub fn say_undoable(&self, text: String, seconds: u32) { self.status.set(Status { text, undo: Some(seconds), ..Status::default() }); }

    pub async fn look_for_version(self) -> Answer<()> {
        self.say(self.t("update_looking"));
        let found: Option<mince_core::update::Update> = ask("new_version", json!({})).await?;
        self.say(match found {
            Some(u) => self.with_values("update_title", &[("version", &u.version)]),
            None => self.with_values("update_none", &[("version", env!("CARGO_PKG_VERSION"))]),
        });
        Ok(())
    }

    pub fn undo(self) {
        self.run(async move {
            let undone: Option<Undone> = ask("undo", json!({})).await?;
            self.say(self.t(undone.as_ref().map_or("nothing_to_undo", |u| &u.key)));
            self.refresh().await?;
            if let Some(u) = undone { self.put_cursor_on_one_of(&u.mails); }
            Ok(())
        });
    }

    pub fn do_to_targets(self, action: impl Fn(&[Envelope]) -> Action) {
        let mails = self.targets();
        self.act(ids(&mails), action(&mails));
    }

    /// The mails deleted: asked first when it is for good.
    pub fn delete(self) {
        let ids = ids(&self.targets());
        if self.folders.with_untracked(|f| in_trash(f, &ids)) { self.popup.set(Some(Popup::Confirm(self.t("delete_for_good"), Command::Act(ids, Action::Delete)))); } else { self.act(ids, Action::Delete); }
    }

    /// Every mail of the spam folder `source` deleted, those not in view too: it can be undone.
    pub fn delete_all_spam(self, source: Source) {
        if !self.folders.with_untracked(|f| is_junk(f, &source)) { return self.fail_with("error_open_spam", ""); }
        self.run(async move {
            let ids = self.all_of(source).await?;
            if ids.is_empty() { self.say(self.t("no_spam")); } else { self.act(ids, Action::Delete); }
            Ok(())
        });
    }

    /// Every mail of the trash `source` deleted for good, once asked.
    pub fn empty_trash(self, source: Source) {
        if !self.folders.with_untracked(|f| is_trash(f, &source)) { return self.fail_with("error_open_trash", ""); }
        self.run(async move {
            let ids = self.all_of(source).await?;
            if ids.is_empty() { self.say(self.t("trash_is_empty")); return Ok(()); }
            let text = self.with_values(if ids.len() == 1 { "trash_empty_one" } else { "trash_empty_many" }, &[("count", &ids.len().to_string())]);
            self.popup.set(Some(Popup::Confirm(text, Command::Act(ids, Action::Delete))));
            Ok(())
        });
    }

    /// Every mail of a folder marked read, or not.
    pub fn mark_all(self, account: String, name: String, read: bool) {
        self.say(self.t("marking"));
        self.whole_folder("mark_all", json!({ "account": account, "name": name, "read": read }), move |count| marked(read, count));
    }

    /// The rules followed by every mail of a folder.
    pub fn apply_rules(self, account: String, name: String) {
        self.say(self.t("rules_applying"));
        self.whole_folder("apply_rules", json!({ "account": account, "name": name }), |count| applied(count).into());
    }

    /// `command` done to a whole folder, then told by the text that `said` gives for the number of its mails.
    fn whole_folder(self, command: &'static str, args: serde_json::Value, said: impl Fn(usize) -> String + 'static) {
        self.run(async move {
            let done = ask::<(usize, bool)>(command, args).await;
            let shown = self.refresh().await;
            let (count, undoable) = done?;
            let text = self.with_values(&said(count), &[("count", &count.to_string())]);
            if undoable { self.say_undoable(text, STAY); } else { self.say(text); }
            shown
        });
    }

    /// The mails of the folder `source`, but those just taken out of it.
    async fn all_of(self, source: Source) -> Answer<Vec<MailId>> {
        let mails: Vec<Envelope> = ask("mails", json!({ "source": source })).await?;
        Ok(ids(&mails).into_iter().filter(|id| !self.leaving(id)).collect())
    }

    pub fn choose_folder(self) {
        let ids = ids(&self.targets());
        if ids.is_empty() { return; }
        if !of_one_account(&ids) { return self.fail_with("error_move_accounts", ""); }
        self.popup.set(Some(Popup::Move(ids)));
    }

    pub fn choose_tag(self) {
        let mails = self.targets();
        if !mails.is_empty() { self.popup.set(Some(Popup::Tag(mails))); }
    }

    // The selection

    /// The line `row` selected, or no longer; `on_to`: with those from the last one selected.
    pub fn pick(self, row: usize, on_to: bool) {
        if self.source.with_untracked(|s| *s == Source::Drafts) { return; }
        let last = self.anchor.get_value().min(self.lines().saturating_sub(1));
        let ids = ids(&self.of_lines(if on_to { last.min(row)..=last.max(row) } else { row..=row }));
        self.picked.update(|p| if !on_to && ids.iter().all(|i| p.contains(i)) { p.retain(|i| !ids.contains(i)); } else { p.extend(ids); });
        self.anchor.set_value(row);
        self.row_at.set(row);
        self.focus.set(Focus::Mails);
    }

    /// Every mail of the list selected, or none when they all are.
    pub fn pick_all(self) {
        let all: HashSet<MailId> = self.mails.with_untracked(|m| m.iter().map(|e| e.id.clone()).collect());
        self.picked.update(|p| if *p == all { p.clear(); } else { *p = all; });
        self.focus.set(Focus::Mails);
    }
}

/// What can be done to the mails selected, over the list.
#[component]
pub fn Selection() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let button = move |a: MailAction| {
        let name = move || ctx.t(&format!("action_{}", a.id()));
        view! { <button class="tool" aria-label=name title=move || format!("{} ({})", name(), ctx.shortcut(a.id())) on:click=move |_| { ctx.focus.set(Focus::Mails); focus_now(".mails"); crate::actions::mail(ctx, a); }>{icon(a.id())}</button> }
    };
    view! {
        <div class="selection" role="toolbar" aria-label=move || ctx.t("selection")>
            <button class="tool" aria-label=move || ctx.t("select_none") title=move || ctx.t("select_none") on:click=move |_| { ctx.picked.update(HashSet::clear); crate::actions::to_mails(ctx); }>{icon("close")}</button>
            <strong>{move || ctx.with_values("selected_count", &[("count", &ctx.picked.with(HashSet::len).to_string())])}</strong>
            <span class="end"></span>
            <Show when=move || { let picked = ctx.picked.get(); ctx.folders.with(|f| in_junk(f, &ctx.mails.with(|m| m.iter().filter(|e| picked.contains(&e.id)).cloned().collect::<Vec<_>>()))) }>{button(MailAction::NotSpam)}</Show>
            {[MailAction::Archive, MailAction::Move, MailAction::Tag, MailAction::ToggleStar, MailAction::ToggleRead, MailAction::Delete].map(button).collect_view()}
        </div>
    }
}
