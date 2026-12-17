//! The tabs: the mailbox, the mails opened aside, the settings.

use crate::api::ask;
use crate::compose::focus_soon;
use crate::icons::icon;
use crate::state::{Answer, Ctx, Focus};
use leptos::prelude::*;
use mince_core::mail::MailId;
use mince_core::tabs::Kind;
use mince_core::wire::{Action, Opened};
use serde_json::json;

impl Ctx {
    pub fn in_settings(&self) -> bool { self.tabs.with(|t| *t.kind() == Kind::Settings) }

    /// Whether the tab in front is the one where a mail is being written.
    pub fn writing_here(&self) -> bool { self.writing.with(Option::is_some) && self.tabs.with(|t| t.id()) == self.writing_in.get() }

    pub fn go_tab(self, to: usize) {
        let kept = self.tabs.try_update(|t| t.go(to, self.opened.get_untracked())).flatten();
        self.shown(kept);
    }

    /// The tab now in front shows `opened`, with the keyboard.
    fn shown(self, opened: Option<Opened>) {
        self.opened.set(opened);
        self.focus.set(if untrack(|| self.writing_here()) { Focus::Compose } else if self.opened.with_untracked(Option::is_some) { Focus::Reader } else { Focus::Mails });
        self.refocus();
    }

    /// The keyboard to the part that had it.
    pub fn refocus(self) {
        focus_soon(if untrack(|| self.in_settings()) { ".tabs [aria-selected=true]" } else {
            match self.focus.get_untracked() { Focus::Compose => ".edit-layer", Focus::Reader => ".reader", _ => ".mails" }
        });
    }

    /// The tab `at` closed; the mail written there goes to the drafts.
    pub async fn close_tab(self, at: usize) -> Answer<()> {
        if self.writing.with_untracked(Option::is_some) && self.tabs.with_untracked(|t| t.id_at(at)) == Some(self.writing_in.get_untracked()) { self.close_compose().await?; }
        if let Some(kept) = self.tabs.try_update(|t| t.close(at)).flatten() { self.shown(kept); }
        Ok(())
    }

    /// The mail `id` in a tab behind, as browsers open links.
    pub async fn open_in_tab(self, id: MailId) -> Answer<()> {
        let mut opened: Opened = ask("read", json!({ "id": id, "images": false })).await?;
        let mark = self.setup.with_untracked(|s| s.settings.mark_read) && !opened.mail.envelope.flags.seen;
        opened.mail.envelope.flags.seen |= mark;
        self.tabs.update(|t| { t.add(Kind::Mail(opened.mail.envelope.subject.clone()), Some(opened)); });
        if mark { self.act(id, Action::Seen(true)).await?; }
        Ok(())
    }

    /// The settings in their tab; `adding`: on the form of a new account.
    pub fn open_settings(self, adding: bool) {
        self.adding.set(adding);
        let there = self.tabs.with_untracked(|t| t.kinds().position(|k| *k == Kind::Settings));
        let at = there.or_else(|| self.tabs.try_update(|t| t.add(Kind::Settings, None))).unwrap_or(0);
        if self.tabs.with_untracked(|t| t.at()) != at { self.go_tab(at); }
    }
}

#[component]
pub fn TabBar() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let tab = move |(at, kind): (usize, Kind)| {
        let (sign, name) = match kind {
            Kind::Mailbox => ("inboxes", ctx.t("tab_mailbox")),
            Kind::Mail(subject) => ("toggle_read", subject),
            Kind::Settings => ("open_settings", ctx.t("action_open_settings")),
        };
        let (front, title) = (ctx.tabs.with(|t| t.at()) == at, name.clone());
        let close = move || ctx.run(ctx.close_tab(at));
        let label = format!("{} {name}", ctx.t("action_close"));
        view! {
            <div class="tab" class:front=front on:auxclick=move |ev| if ev.button() == 1 { close(); }>
                <button role="tab" aria-selected=front.to_string() title=title on:click=move |_| ctx.go_tab(at)>{icon(sign)}<span>{name}</span></button>
                {(at > 0).then(|| view! { <button class="tool" aria-label=label on:click=move |_| close()>{icon("close")}</button> })}
            </div>
        }
    };
    move || ctx.tabs.with(|t| t.several()).then(|| view! {
        <div class="tabbar" role="tablist" aria-label=ctx.t("tabs")>{ctx.tabs.with(|t| t.kinds().cloned().enumerate().collect::<Vec<_>>()).into_iter().map(tab).collect_view()}</div>
    })
}
