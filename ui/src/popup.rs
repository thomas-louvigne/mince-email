//! What opens over the window: a list to choose from, a question.

use crate::api::ask;
use crate::state::{Ctx, Focus};
use crate::actions;
use leptos::prelude::*;
use mince_core::contact::ContactId;
use mince_core::folders::{parents, title};
use mince_core::keybindings::Place;
use mince_core::list::tag_choices;
use mince_core::mail::{Envelope, Folder, MailId};
use mince_core::names::fold;
use mince_core::tags::paint;
use mince_core::wire::{Action, Source};
use serde_json::json;

/// What a line chosen, or a yes, does.
#[derive(Debug, Clone, PartialEq)]
pub enum Command { None, /** The name of the folder to change, in its line. */ Rename(Folder), Run(Place, &'static str), Act(Vec<MailId>, Action), DeleteDraft(String), DeleteAllSpam(Source), EmptyTrash(Source), /** Every mail of this folder of the account marked read, or not. */ MarkAll(String, String, bool), DeleteSignature(String), /** The file of the configuration closed, its changes lost. */ DropFile, RemoveAccount(String), DeleteContact(ContactId), /** A new tag for these mails, its place asked. */ NewTag(Vec<MailId>, String), CreateFolder(String, String), /** In this account, the folder and the name it shows. */ DeleteFolder(String, String, String), /** The colour of this tag. */ Color(String, Option<&'static str>), Open(Box<Popup>) }

/// What the line typed is for.
#[derive(Debug, Clone, PartialEq)]
pub enum AskFor { Search, Link, /** Its name, in this account and this tag. */ Folder(String, Option<String>) }

/// What a new folder is made for.
#[derive(Debug, Clone, PartialEq)]
pub enum New { Tag(Vec<MailId>), Folder(String) }

impl New {
    fn made(&self, name: String) -> Command { match self { New::Tag(ids) => Command::Act(ids.clone(), Action::Tag(name, true)), New::Folder(account) => Command::CreateFolder(account.clone(), name) } }
    fn accounts(&self) -> Vec<&str> { match self { New::Tag(ids) => ids.iter().map(|i| i.account.as_str()).collect(), New::Folder(a) => vec![a] } }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Popup { Commands, Shortcuts, Move(Vec<MailId>), Tag(Vec<Envelope>), /** Where the new folder of this name goes. */ Place(New, String), Ask(AskFor, String), Confirm(String, Command), /** Its lines with their icons, at this place. */ Menu(Vec<(&'static str, String, Command)>, (f64, f64)) }

impl Ctx {
    /// The popup closed, the keyboard back to where it was.
    pub fn close_popup(self) {
        self.popup.set(None);
        self.refocus();
    }

    pub fn command(self, command: Command) {
        match command {
            Command::None => {}
            Command::Rename(f) => self.renaming.set(Some((f.clone(), self.name_alone(&f)))),
            Command::Run(place, id) => { actions::run(self, place, id, ""); }
            Command::Act(ids, action) => self.act(ids, action),
            Command::DropFile => { self.status.set(Default::default()); self.leave_compose(); }
            Command::DeleteSignature(file) => self.run(async move { ask::<()>("delete_signature", json!({ "file": file })).await?; self.load_setup().await }),
            Command::DeleteAllSpam(source) => self.delete_all_spam(source),
            Command::EmptyTrash(source) => self.empty_trash(source),
            Command::MarkAll(account, name, read) => self.mark_all(account, name, read),
            Command::DeleteDraft(file) => self.run(async move { ask::<()>("delete_draft", json!({ "file": file })).await?; self.reload().await }),
            Command::NewTag(ids, name) => self.place(New::Tag(ids), name),
            Command::CreateFolder(account, name) => self.run(async move {
                ask::<()>("create_folder", json!({ "account": account, "name": name })).await?;
                self.refresh().await?;
                self.say(self.with_values("folder_created", &[("name", &name)]));
                Ok(())
            }),
            Command::DeleteFolder(account, name, shown) => self.run(async move {
                ask::<()>("delete_folder", json!({ "account": account, "name": name })).await?;
                // Its colour is gone with it
                self.load_setup().await?;
                self.refresh().await?;
                self.say(self.with_values("folder_deleted", &[("name", &shown)]));
                Ok(())
            }),
            Command::Color(tag, color) => {
                let mut s = self.setup.with_untracked(|s| s.settings.clone());
                self.folders.with_untracked(|f| paint(&mut s.tag_colors, &tag, color, f));
                self.run(self.set_settings(s));
            }
            Command::Open(popup) => self.popup.set(Some(*popup)),
            Command::DeleteContact(id) => self.run(self.delete_contact(id)),
            Command::RemoveAccount(name) => self.run(async move {
                ask::<()>("remove_account", json!({ "name": name })).await?;
                self.load_setup().await?;
                self.forget_accounts();
                self.refresh().await
            }),
        }
    }

    /// Where the new folder goes, asked when it can be in another.
    pub fn place(self, new: New, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() { return; }
        let alone = name.contains('/') || self.folders.with_untracked(|f| parents(f, &new.accounts()).is_empty());
        if alone { self.command(new.made(name)); } else { self.popup.set(Some(Popup::Place(new, name))); }
    }

    /// The lines of `popup`; `typed`: what shortens them.
    fn choices(&self, popup: &Popup, typed: &str) -> Vec<(String, String, Command)> {
        let label = |id: &str| self.t(&format!("action_{id}"));
        match popup {
            Popup::Commands => {
                let ids = |p: Place| p.actions().into_iter().map(move |id| (p, id));
                let places: Vec<(Place, &'static str)> = if self.in_settings() { ids(Place::App).collect() } else if self.in_contacts() { ids(Place::Contacts).chain(ids(Place::App)).collect() } else if self.writing_here() { ids(Place::Compose).chain(ids(Place::Editor)).chain(ids(Place::App)).collect() } else { ids(Place::Mail).chain(ids(Place::App)).collect() };
                places.into_iter().map(|(p, id)| (label(id), self.shortcut(id), Command::Run(p, id))).collect()
            }
            Popup::Shortcuts => Place::ALL.into_iter().filter(|p| *p != Place::Vi || self.setup.with(|s| s.keybindings.is_vi()))
                .flat_map(|p| p.actions().into_iter().map(move |id| (p, id))).map(|(p, id)| (format!("{} · {}", self.t(place_label(p)), label(id)), self.shortcut(id), Command::None))
                .filter(|(_, keys, _)| !keys.is_empty()).collect(),
            Popup::Move(ids) => self.folders.with(|all| all.iter().filter(|f| ids.first().is_some_and(|id| f.account == id.account && f.name != id.folder)).map(|f| (title(all, f, &f.label, |k| self.t(k)), String::new(), Command::Act(ids.clone(), Action::Move(f.name.clone())))).collect()),
            Popup::Tag(mails) => {
                let ids: Vec<MailId> = mails.iter().map(|e| e.id.clone()).collect();
                let tags = self.folders.with(|f| tag_choices(f, mails));
                // A name typed that is no tag yet makes one
                let new = (!typed.is_empty() && !tags.iter().any(|(t, _)| t == typed)).then(|| (self.with_values("tag_create", &[("name", typed)]), String::new(), Command::NewTag(ids.clone(), typed.into())));
                tags.into_iter().map(|(name, on)| (name.clone(), if on { "✓".into() } else { String::new() }, Command::Act(ids.clone(), Action::Tag(name, !on)))).chain(new).collect()
            }
            Popup::Place(new, name) => std::iter::once((self.t("folder_alone"), String::new(), new.made(name.clone())))
                .chain(self.folders.with(|f| parents(f, &new.accounts())).into_iter().map(|p| (self.with_values("folder_inside", &[("name", &p)]), String::new(), new.made(format!("{p}/{name}"))))).collect(),
            _ => vec![],
        }
    }
}

pub fn place_label(p: Place) -> &'static str {
    match p { Place::App => "place_app", Place::Mail => "place_mail", Place::Contacts => "place_contacts", Place::Compose => "place_compose", Place::Editor => "place_editor", Place::Vi => "place_vi" }
}

#[component]
pub fn Popups() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    move || ctx.popup.get().map(|p| match p {
        Popup::Commands => view! { <Choose title="action_command_list" popup=p/> }.into_any(),
        Popup::Shortcuts => view! { <Choose title="action_show_shortcuts" popup=p/> }.into_any(),
        Popup::Move(_) => view! { <Choose title="move_to" popup=p/> }.into_any(),
        Popup::Menu(lines, at) => view! { <crate::menu::Menu lines=lines at=at/> }.into_any(),
        Popup::Place(..) => view! { <Choose title="folder_where" popup=p/> }.into_any(),
        Popup::Tag(_) => view! { <Choose title="tag_title" popup=p/> }.into_any(),
        Popup::Ask(what, text) => view! { <AskView what=what text=text/> }.into_any(),
        Popup::Confirm(text, then) => view! { <Confirm text=text then=then/> }.into_any(),
    })
}

/// A window of its own: it keeps the keyboard, Escape closes it.
#[component]
pub fn Dialog(class: &'static str, children: Children) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move |_| if let Some(d) = node.get() {
        let _ = d.show_modal();
        // One that takes the place of another does not get the keyboard by itself
        crate::compose::focus_soon("dialog [autofocus]");
    });
    view! { <dialog class=class node_ref=node on:cancel=move |ev: web_sys::Event| { ev.prevent_default(); ctx.close_popup(); }>{children()}</dialog> }
}

/// A list, shortened by typing.
#[component]
fn Choose(title: &'static str, popup: Popup) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let heading = match &popup { Popup::Place(_, name) => ctx.with_values(title, &[("name", name)]), _ => ctx.t(title) };
    // The only line that is not a tag
    let alone = StoredValue::new(matches!(popup, Popup::Place(..)).then(|| ctx.t("folder_alone")));
    let (filter, set_filter) = signal(String::new());
    let (at, set_at) = signal(0usize);
    let found = Memo::new(move |_| {
        let typed = filter.get();
        let wanted = fold(typed.trim());
        ctx.choices(&popup, typed.trim()).into_iter().filter(|(label, keys, _)| fold(label).contains(&wanted) || fold(keys).contains(&wanted)).collect::<Vec<_>>()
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
            <h2>{heading}</h2>
            <input type="text" autofocus role="combobox" aria-expanded="true" aria-controls="choices" aria-activedescendant=move || format!("choice-{}", at.get()) aria-label=ctx.t("filter") placeholder=ctx.t("filter")
                on:input=move |ev| { set_filter.set(event_target_value(&ev)); set_at.set(0); } on:keydown=key/>
            <ul id="choices" role="listbox">{move || found.get().into_iter().enumerate().map(|(i, (label, keys, _))| { let class = alone.with_value(|a| (a.as_ref() == Some(&label)).then_some("alone")); view! {
                <li id=format!("choice-{i}") class=class role="option" aria-selected=move || (at.get() == i).to_string() on:click=move |_| choose(i)><span>{label}</span><kbd>{keys}</kbd></li>
            } }).collect_view()}</ul>
        </Dialog>
    }
}

#[component]
fn AskView(what: AskFor, text: String) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Input>::new();
    let searching = what == AskFor::Search;
    let label = ctx.t(match &what { AskFor::Folder(..) => "folder_name", AskFor::Search => "search_prompt", AskFor::Link => "action_insert_link" });
    let done = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let text = node.get_untracked().map(|n| n.value()).unwrap_or_default();
        ctx.close_popup();
        match what.clone() {
            AskFor::Folder(account, Some(tag)) => if !text.trim().is_empty() { ctx.command(Command::CreateFolder(account, format!("{tag}/{}", text.trim()))); },
            AskFor::Folder(account, None) => ctx.place(New::Folder(account), text),
            AskFor::Search if !text.trim().is_empty() => { ctx.focus.set(Focus::Mails); ctx.show(Source::Search(text)); }
            AskFor::Search => {}
            AskFor::Link => ctx.editor.update(|e| if let Some(e) = e { e.put_link(&text); }),
        }
    };
    view! { <Dialog class="ask"><form on:submit=done><label>{label}<input type="text" autofocus node_ref=node value=text/></label>{searching.then(|| view! { <p class="help">{ctx.t("search_help")}</p> })}</form></Dialog> }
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
