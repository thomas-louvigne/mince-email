//! What opens over the window: a list to choose from, a question.

use crate::api::ask;
use crate::state::{Ctx, Focus};
use crate::{actions, editor};
use leptos::prelude::*;
use mince_core::keybindings::Place;
use mince_core::mail::MailId;
use mince_core::names::fold;
use mince_core::wire::{Action, Source};
use serde_json::json;

/// What a line chosen, or a yes, does.
#[derive(Debug, Clone, PartialEq)]
pub enum Command { None, Run(Place, &'static str), Act(MailId, Action), DeleteDraft(String), RemoveAccount(String) }

/// What the line typed is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AskFor { Search, Link }

#[derive(Debug, Clone, PartialEq)]
pub enum Popup { Commands, Shortcuts, Move(MailId), Ask(AskFor, String), Confirm(String, Command) }

impl Ctx {
    /// The popup closed, the keyboard back to where it was.
    pub fn close_popup(self) {
        self.popup.set(None);
        self.refocus();
    }

    fn command(self, command: Command) {
        match command {
            Command::None => {}
            Command::Run(place, id) => { actions::run(self, place, id, ""); }
            Command::Act(id, action) => self.run(self.act(id, action)),
            Command::DeleteDraft(file) => self.run(async move { ask::<()>("delete_draft", json!({ "file": file })).await?; self.reload().await }),
            Command::RemoveAccount(name) => self.run(async move {
                ask::<()>("remove_account", json!({ "name": name })).await?;
                self.load_setup().await?;
                self.forget_accounts();
                self.refresh().await
            }),
        }
    }

    fn choices(&self, popup: &Popup) -> Vec<(String, String, Command)> {
        let label = |id: &str| self.t(&format!("action_{id}"));
        match popup {
            Popup::Commands => {
                let ids = |p: Place| p.actions().into_iter().map(move |id| (p, id));
                let places: Vec<(Place, &'static str)> = if self.in_settings() { ids(Place::App).collect() } else if self.writing_here() { ids(Place::Compose).chain(ids(Place::Editor)).chain(ids(Place::App)).collect() } else { ids(Place::Mail).chain(ids(Place::App)).collect() };
                places.into_iter().map(|(p, id)| (label(id), self.shortcut(id), Command::Run(p, id))).collect()
            }
            Popup::Shortcuts => Place::ALL.into_iter().filter(|p| *p != Place::Vi || self.setup.with(|s| s.keybindings.is_vi()))
                .flat_map(|p| p.actions().into_iter().map(move |id| (p, id))).map(|(p, id)| (format!("{} · {}", self.t(place_label(p)), label(id)), self.shortcut(id), Command::None))
                .filter(|(_, keys, _)| !keys.is_empty()).collect(),
            Popup::Move(id) => self.folders.with(|f| f.iter().filter(|f| f.account == id.account && f.name != id.folder).map(|f| (f.label.clone(), String::new(), Command::Act(id.clone(), Action::Move(f.name.clone())))).collect()),
            _ => vec![],
        }
    }
}

pub fn place_label(p: Place) -> &'static str {
    match p { Place::App => "place_app", Place::Mail => "place_mail", Place::Compose => "place_compose", Place::Editor => "place_editor", Place::Vi => "place_vi" }
}

#[component]
pub fn Popups() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    move || ctx.popup.get().map(|p| match p {
        Popup::Commands => view! { <Choose title="action_command_list" popup=p/> }.into_any(),
        Popup::Shortcuts => view! { <Choose title="action_show_shortcuts" popup=p/> }.into_any(),
        Popup::Move(_) => view! { <Choose title="move_to" popup=p/> }.into_any(),
        Popup::Ask(what, text) => view! { <AskView what=what text=text/> }.into_any(),
        Popup::Confirm(text, then) => view! { <Confirm text=text then=then/> }.into_any(),
    })
}

/// A window of its own: it keeps the keyboard, Escape closes it.
#[component]
pub fn Dialog(class: &'static str, children: Children) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move |_| if let Some(d) = node.get() { let _ = d.show_modal(); });
    view! { <dialog class=class node_ref=node on:cancel=move |ev: web_sys::Event| { ev.prevent_default(); ctx.close_popup(); }>{children()}</dialog> }
}

/// A list, shortened by typing.
#[component]
fn Choose(title: &'static str, popup: Popup) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (filter, set_filter) = signal(String::new());
    let (at, set_at) = signal(0usize);
    let found = Memo::new(move |_| {
        let wanted = fold(&filter.get());
        ctx.choices(&popup).into_iter().filter(|(label, keys, _)| fold(label).contains(&wanted) || fold(keys).contains(&wanted)).collect::<Vec<_>>()
    });
    let choose = move |i: usize| if let Some((_, _, c)) = found.with_untracked(|f| f.get(i).cloned()) { ctx.close_popup(); ctx.command(c); };
    Effect::new(move |_| {
        at.get();
        request_animation_frame(|| if let Ok(Some(e)) = document().query_selector("dialog [aria-selected=true]") {
            let nearest = web_sys::ScrollIntoViewOptions::new();
            nearest.set_block(web_sys::ScrollLogicalPosition::Nearest);
            e.scroll_into_view_with_scroll_into_view_options(&nearest);
        });
    });
    let key = move |ev: web_sys::KeyboardEvent| {
        let last = found.with_untracked(Vec::len).saturating_sub(1);
        match ev.key().as_str() {
            "Enter" => choose(at.get_untracked()),
            "ArrowDown" => set_at.update(|a| *a = (*a + 1).min(last)),
            "ArrowUp" => set_at.update(|a| *a = a.saturating_sub(1)),
            "PageDown" => set_at.update(|a| *a = (*a + 10).min(last)),
            "PageUp" => set_at.update(|a| *a = a.saturating_sub(10)),
            _ => return,
        }
        ev.prevent_default();
    };
    view! {
        <Dialog class="choose">
            <h2>{ctx.t(title)}</h2>
            <input type="text" autofocus role="combobox" aria-expanded="true" aria-controls="choices" aria-activedescendant=move || format!("choice-{}", at.get()) aria-label=ctx.t("filter") placeholder=ctx.t("filter")
                on:input=move |ev| { set_filter.set(event_target_value(&ev)); set_at.set(0); } on:keydown=key/>
            <ul id="choices" role="listbox">{move || found.get().into_iter().enumerate().map(|(i, (label, keys, _))| view! {
                <li id=format!("choice-{i}") role="option" aria-selected=move || (at.get() == i).to_string() on:click=move |_| choose(i)><span>{label}</span><kbd>{keys}</kbd></li>
            }).collect_view()}</ul>
        </Dialog>
    }
}

#[component]
fn AskView(what: AskFor, text: String) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Input>::new();
    let done = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let text = node.get_untracked().map(|n| n.value()).unwrap_or_default();
        ctx.close_popup();
        match what {
            AskFor::Search if !text.trim().is_empty() => { ctx.focus.set(Focus::Mails); ctx.show(Source::Search(text)); }
            AskFor::Search => {}
            AskFor::Link => editor::link(ctx, &text),
        }
    };
    let label = ctx.t(match what { AskFor::Search => "search_prompt", AskFor::Link => "action_insert_link" });
    view! { <Dialog class="ask"><form on:submit=done><label>{label}<input type="text" autofocus node_ref=node value=text/></label></form></Dialog> }
}

#[component]
fn Confirm(text: String, then: Command) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    view! {
        <Dialog class="ask">
            <p>{text}</p>
            <div class="toolbar">
                <button autofocus on:click=move |_| ctx.close_popup()>{ctx.t("no")}</button>
                <button class="danger" on:click=move |_| { ctx.close_popup(); ctx.command(then.clone()); }>{ctx.t("yes")}</button>
            </div>
        </Dialog>
    }
}
