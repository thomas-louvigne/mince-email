//! The field of the search over the list, which looks while it is typed, and the filters
//! proposed under it, in the rules too.

use crate::icons::icon;
use crate::state::{Ctx, Focus};
use crate::{actions, compose::focus_soon};
use leptos::html::Input;
use leptos::prelude::*;
use mince_core::account::mailboxes;
use mince_core::keybindings::display;
use mince_core::query::{has, judged, toggled, Query, Verdict, FILTERS};
use mince_core::wire::Source;
use std::time::Duration;

/// How long nothing is typed before the mails are looked for.
const PAUSE: Duration = Duration::from_millis(200);
/// How long the filters stay once the keyboard is gone: the click that took it ends where it began.
const STAY: Duration = Duration::from_millis(300);

impl Ctx {
    /// The keyboard to the field, its list in view.
    pub fn start_search(self) {
        actions::to_list(self);
        let field = ".search-bar input";
        // In the place of the list, what is written goes to the drafts
        if untrack(|| self.writing_here()) && self.setup.with_untracked(|s| !s.settings.beside) {
            self.run(async move { self.close_compose().await?; focus_soon(field); Ok(()) });
        } else { focus_soon(field); }
    }

    /// The mails found by what is typed; nothing typed, those shown before.
    fn find(self, text: &str) {
        let shown = self.source.with_untracked(|s| if let Source::Search(q) = s { Some(q.clone()) } else { None });
        if text.trim().is_empty() { if shown.is_some() { self.leave_search(); } }
        // A filter still without its value looks for nothing
        else if shown.as_deref() != Some(text) && !Query::parse(text).is_empty() { self.show(Source::Search(text.into())); }
    }
}

#[component]
pub fn SearchBar() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<Input>::new();
    let text = RwSignal::new(String::new());
    // Another place shown, by a click or by Escape: nothing is searched there
    Effect::new(move |_| text.set(ctx.source.with(|s| if let Source::Search(q) = s { q.clone() } else { String::new() })));
    let typed = move || {
        let now = text.get_untracked();
        if now.is_empty() { return ctx.find(&now); }
        set_timeout(move || if text.try_get_untracked().is_some_and(|t| t == now) { ctx.find(&now); }, PAUSE);
    };
    let leave = move || { text.set(String::new()); ctx.find(""); actions::to_mails(ctx); };
    let key = move |ev: web_sys::KeyboardEvent| {
        if ev.is_composing() { return; }
        match ev.key().as_str() {
            "Enter" | "ArrowDown" => { ctx.find(&text.get_untracked()); actions::to_mails(ctx); }
            "Escape" => leave(),
            _ => return,
        }
        ev.prevent_default();
    };
    let prompt = move || ctx.t("search_prompt");
    view! {
        <div class="search-bar" role="search"><Search>
            <div class="search-field">{icon("search")}
                <input type="text" node_ref=node spellcheck="false" autocomplete="off" disabled=move || ctx.setup.with(|s| mailboxes(&s.accounts).next().is_none())
                    aria-label=prompt placeholder=prompt title=move || format!("{}\n{}", ctx.shortcut("search"), ctx.t("search_help")) prop:value=text
                    on:focus=move |_| ctx.focus.set(Focus::Mails) on:input=move |ev| { text.set(event_target_value(&ev)); typed(); } on:keydown=key/>
                <Show when=move || !text.with(String::is_empty)><button class="tool" aria-label=move || ctx.t("search_leave") title=move || format!("{} ({})", ctx.t("search_leave"), display("Escape")) on:click=move |_| leave()>{icon("close")}</button></Show>
            </div>
            <Said verdict=Signal::derive(move || text.with(|t| judged(t)))/>
            <Filters text node typed/>
        </Search></div>
    }
}

/// A field with its filters, seen once it has the keyboard, until it is gone; `stays`: for good, so
/// that a form does not move under the mouse.
#[component]
pub fn Search(#[prop(optional)] stays: bool, children: Children) -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    let (open, set_open) = signal(false);
    let left = move |_| set_timeout(move || {
        let here = document().active_element();
        if node.try_get_untracked().flatten().is_some_and(|n| !stays && !n.contains(here.as_deref())) { set_open.try_set(false); }
    }, STAY);
    view! { <div class="search" class:open=open node_ref=node on:focusin=move |_| set_open.set(true) on:focusout=left>{children()}</div> }
}

/// The filters to put in the field `node`, that holds `text`.
#[component]
pub fn Filters(text: RwSignal<String>, node: NodeRef<Input>, typed: impl Fn() + Copy + Send + 'static) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let filters = FILTERS.map(|key| {
        let what = move || ctx.t(&format!("{key}_typed"));
        let press = move |_| {
            text.update(|t| *t = toggled(t, &what()));
            if let Some(n) = node.get_untracked() { let _ = n.focus(); }
            typed();
        };
        // The button does not take the keyboard: the field would lose it, and the buttons go
        view! { <button type="button" title=what aria-pressed=move || text.with(|t| has(t, &what())).to_string() on:mousedown=|ev| ev.prevent_default() on:click=press>{move || ctx.t(key)}</button> }
    });
    view! { <div class="filters">{filters.collect_view()}</div> }
}

/// What is said of a search under its field, while it is typed.
#[component]
pub fn Said(verdict: Signal<Option<Verdict>>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let said = move || verdict.get().map(|v| {
        let (class, sign, said) = match v { Ok(key) => ("verdict right", "check", ctx.t(key)), Err((key, detail)) => ("verdict wrong", "close", ctx.with_values(key, &[("detail", &detail)])) };
        view! { <p class=class>{icon(sign)}<span>{said}</span></p> }
    });
    view! { <div role="status">{said}</div> }
}
