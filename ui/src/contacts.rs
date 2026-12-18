//! The tab of the contacts: their list, the one chosen, and the forms in its place.

use crate::api::ask;
use crate::compose::focus_soon;
use crate::icons::icon;
use crate::popup::{Command, Popup};
use crate::state::{Answer, Ctx};
use leptos::prelude::*;
use mince_core::compose::Draft;
use mince_core::contact::{kind_text, Contact, ContactId, Contacts, Labeled, Typed};
use mince_core::keybindings::{AppAction, ContactAction};
use mince_core::tabs::Kind;
use serde_json::json;

/// What the tab shows, kept while another is in front.
#[derive(Clone, Copy)]
pub struct Cards {
    data: RwSignal<Contacts>,
    filter: RwSignal<String>,
    at: RwSignal<Option<ContactId>>,
    /// The contact changed, or a new one, in place of the one chosen.
    form: RwSignal<Option<Option<Contact>>>,
    /// The form of the server is asked for, in the settings.
    pub connecting: RwSignal<bool>,
    /// The login of the mails was tried: once is enough.
    tried: StoredValue<bool>,
    /// The contacts of the filter.
    found: Memo<Vec<Contact>>,
}

impl Cards {
    pub fn new() -> Self {
        let (data, filter) = (RwSignal::new(Contacts::default()), RwSignal::new(String::new()));
        let found = Memo::new(move |_| data.with(|d| filter.with(|f| d.all.iter().filter(|c| c.fits(f)).cloned().collect())));
        Self { data, filter, found, at: RwSignal::new(None), form: RwSignal::new(None), connecting: RwSignal::new(false), tried: StoredValue::new(false) }
    }

    /// What `f` finds in all of them.
    pub fn proposed<T>(&self, f: impl FnOnce(&[Contact]) -> T) -> T { self.data.with_untracked(|d| f(&d.all)) }

    /// The place in the list of the contact chosen, else the first one.
    fn place(&self) -> usize { self.at.with(|at| self.found.with(|f| at.as_ref().and_then(|id| f.iter().position(|c| c.id == *id)))).unwrap_or(0) }

    fn current(&self) -> Option<Contact> { let at = self.place(); self.found.with(|f| f.get(at).cloned()) }
}

impl Ctx {
    pub fn in_contacts(&self) -> bool { self.tabs.with(|t| *t.kind() == Kind::Contacts) }

    pub fn open_contacts(self) {
        self.open_tab(Kind::Contacts);
        self.run(async move {
            self.load_contacts().await?;
            if self.cards.data.with_untracked(|d| d.server.is_set()) || self.cards.tried.get_value() { return Ok(()); }
            self.cards.tried.set_value(true);
            self.say(self.t("contacts_connecting"));
            if !matches!(self.find_contacts(None).await, Ok(true)) { self.fail_with("contacts_not_found", ""); }
            Ok(())
        });
    }

    /// The contacts looked for with the login of the mails; whether they are there now.
    pub async fn find_contacts(self, account: Option<String>) -> Answer<bool> {
        let Some(count) = ask::<Option<usize>>("find_contacts", json!({ "account": account })).await? else { return Ok(false) };
        self.contacts_here(count).await?;
        Ok(true)
    }

    /// A server just connected.
    pub async fn contacts_here(self, count: usize) -> Answer<()> {
        self.load_setup().await?;
        self.load_contacts().await?;
        self.succeed(self.with_values("contacts_connected", &[("count", &count.to_string())]));
        Ok(())
    }

    pub async fn load_contacts(self) -> Answer<()> { self.cards.data.set(ask("contacts", json!({})).await?); Ok(()) }

    fn step_contact(&self, n: isize) {
        let last = self.cards.found.with_untracked(Vec::len).saturating_sub(1) as isize;
        let to = (untrack(|| self.cards.place()) as isize).saturating_add(n).clamp(0, last) as usize;
        self.cards.at.set(self.cards.found.with_untracked(|f| f.get(to).map(|c| c.id.clone())));
    }

    pub fn contact(self, action: ContactAction) {
        let here = untrack(|| self.cards.current());
        let cards = self.cards;
        match action {
            ContactAction::Next => self.step_contact(1),
            ContactAction::Previous => self.step_contact(-1),
            ContactAction::First => self.step_contact(isize::MIN),
            ContactAction::Last => self.step_contact(isize::MAX),
            ContactAction::Find => focus_soon(".cards-list input"),
            ContactAction::Write => if let Some(c) = here {
                match c.emails.first() { Some(e) => self.write_to(c.recipient(&e.value)), None => self.fail_with("error_contact_no_email", "") }
            },
            ContactAction::New if cards.data.with_untracked(|d| d.server.is_set()) => {
                if cards.data.with_untracked(|d| d.writable().is_empty()) { return self.fail_with("error_book_locked", ""); }
                cards.form.set(Some(None));
            }
            ContactAction::New | ContactAction::Server => { cards.connecting.set(true); return self.open_settings(false); }
            ContactAction::Edit => if here.is_some() { cards.form.set(Some(here)); },
            ContactAction::Delete => if let Some(c) = here { self.popup.set(Some(Popup::Confirm(self.with_values("contact_delete", &[("name", c.shown())]), Command::DeleteContact(c.id)))); },
        }
        if cards.form.with_untracked(Option::is_some) { focus_soon(".card-shown input"); }
    }

    fn write_to(self, recipient: String) {
        let account = self.account();
        self.run(async move {
            let draft: Draft = ask("new_draft", json!({ "account": account })).await?;
            self.compose(Draft { to: recipient, ..draft }, None).await
        });
    }

    pub fn sync_contacts(self) {
        self.say(self.t("contacts_connecting"));
        self.run(async move {
            ask::<()>("sync_contacts", json!({})).await?;
            self.load_contacts().await?;
            self.say(self.t("contacts_synced"));
            Ok(())
        });
    }

    pub async fn delete_contact(self, id: ContactId) -> Answer<()> {
        ask::<()>("delete_contact", json!({ "id": id })).await?;
        self.say(self.t("contact_deleted"));
        self.load_contacts().await
    }

    /// Escape: out of the form, then of the filter; false when there is neither.
    pub fn leave_contact(&self) -> bool {
        if self.cards.form.with_untracked(Option::is_some) { self.cards.form.set(None); }
        else if self.cards.filter.with_untracked(|f| !f.is_empty()) { self.cards.filter.set(String::new()); }
        else if crate::keys::active::<web_sys::HtmlElement>(".cards-list input").is_none() { return false; }
        focus_soon(".cards-list ul");
        true
    }
}

#[component]
pub fn ContactsView() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let cards = ctx.cards;
    let tool = move |id: &'static str, sign: &'static str, act: fn(Ctx)| {
        let name = move || ctx.t(&format!("action_{id}"));
        view! { <button class="tool" aria-label=name title=move || format!("{} ({})", name(), ctx.shortcut(id)) on:click=move |_| act(ctx)>{icon(sign)}</button> }
    };
    // The one chosen stays in view
    Effect::new(move |_| {
        cards.at.track();
        request_animation_frame(|| if let Ok(Some(e)) = document().query_selector(".cards-list [aria-selected=true]") {
            let nearest = web_sys::ScrollIntoViewOptions::new();
            nearest.set_block(web_sys::ScrollLogicalPosition::Nearest);
            e.scroll_into_view_with_scroll_into_view_options(&nearest);
        });
    });
    let chosen = Memo::new(move |_| cards.found.with(|f| f.get(cards.place()).map(|c| c.id.clone())));
    let filter_key = move |ev: web_sys::KeyboardEvent| {
        match ev.key().as_str() { "ArrowDown" => ctx.step_contact(1), "ArrowUp" => ctx.step_contact(-1), "Enter" => focus_soon(".cards-list ul"), _ => return }
        ev.prevent_default();
    };
    let shown = move || match cards.form.get() {
        Some(was) => view! { <ContactForm was=was/> }.into_any(),
        None => match cards.current() {
            Some(c) => view! { <Card contact=c/> }.into_any(),
            None if cards.data.with(|d| d.server.is_set()) => view! { <p class="empty">{ctx.t("contacts_choose")}</p> }.into_any(),
            None => view! { <div class="empty"><p>{ctx.t("contacts_connect")}</p><button class="main" on:click=move |_| ctx.contact(ContactAction::Server)>{ctx.t("contacts_do_connect")}</button></div> }.into_any(),
        },
    };
    view! {
        <main class="contacts">
            <section class="cards-list">
                <header><h2>{move || ctx.t("action_open_contacts")}</h2><div class="tools">
                    {tool("sync", "sync", |c| crate::actions::app(c, AppAction::Sync))}
                    {tool("contact_server", "open_settings", |c| c.contact(ContactAction::Server))}
                    {tool("new_contact", "add", |c| c.contact(ContactAction::New))}
                </div></header>
                <input type="search" aria-label=move || ctx.t("action_find_contact") placeholder=move || ctx.t("action_find_contact") prop:value=cards.filter on:input=move |ev| cards.filter.set(event_target_value(&ev)) on:keydown=filter_key/>
                <ul role="listbox" tabindex="0" aria-label=move || ctx.t("action_open_contacts")>
                    <For each=move || cards.found.get() key=|c| c.clone() let:c>
                        {
                            let (id, here) = (c.id.clone(), c.id.clone());
                            view! { <li role="option" aria-selected=move || (chosen.with(|at| at.as_ref() == Some(&here))).to_string() on:click=move |_| { cards.form.set(None); cards.at.set(Some(id.clone())); }>
                                <strong>{c.shown().to_string()}</strong><span>{c.detail().to_string()}</span>
                            </li> }
                        }
                    </For>
                </ul>
                {move || (cards.found.with(Vec::is_empty) && cards.data.with(|d| d.server.is_set())).then(|| view! { <p class="empty">{ctx.t("contacts_none")}</p> })}
            </section>
            <section class="card-shown">{shown}</section>
        </main>
    }
}

#[component]
fn Card(contact: Contact) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let kind = move |l: &Labeled| kind_text(&l.kind).map_or(l.kind.clone(), |k| ctx.t(k));
    let row = move |key: &'static str, kind: String, value: AnyView| view! { <dt>{ctx.t(key)}<small>{kind}</small></dt><dd>{value}</dd> };
    let text = |l: &Labeled| l.value.clone().into_any();
    let c = contact.clone();
    let emails = c.emails.iter().map(|e| { let to = c.recipient(&e.value); row("contact_email", kind(e), view! { <button class="link" title=ctx.t("action_write_to_contact") on:click=move |_| ctx.write_to(to.clone())>{e.value.clone()}</button> }.into_any()) }).collect_view();
    let phones = c.phones.iter().map(|p| row("contact_phone", kind(p), text(p))).collect_view();
    let addresses = c.addresses.iter().map(|a| row("contact_address", kind(a), text(a))).collect_view();
    // Which book, when there are several
    let book = ctx.cards.data.with(|d| (d.books.len() > 1).then(|| d.books.iter().find(|b| b.url == c.id.book).map(|b| b.name.clone())).flatten());
    let locked = ctx.cards.data.with(|d| d.books.iter().any(|b| b.url == c.id.book && !b.writable));
    let action = move |a: ContactAction, sign: &'static str, class: &'static str, off: bool| view! {
        <button class=class disabled=off title=move || ctx.shortcut(a.id()) on:click=move |_| ctx.contact(a)>{icon(sign)}{ctx.t(&format!("action_{}", a.id()))}</button>
    };
    view! {
        <div class="toolbar">
            {action(ContactAction::Write, "compose", "main", c.emails.is_empty())}
            {action(ContactAction::Edit, "edit", "quiet", locked)}
            {action(ContactAction::Delete, "delete_mail", "quiet", locked)}
        </div>
        <h1>{c.shown().to_string()}</h1>
        {(!c.organization.is_empty() && c.organization != c.shown()).then(|| view! { <p class="organization">{c.organization.clone()}</p> })}
        <dl>
            {emails}{phones}{addresses}
            {(!c.birthday.is_empty()).then(|| row("contact_birthday", String::new(), c.birthday.clone().into_any()))}
            {(!c.note.is_empty()).then(|| row("contact_note", String::new(), c.note.clone().into_any()))}
            {book.map(|b| row("contact_book", String::new(), b.into_any()))}
        </dl>
    }
}

/// The buttons under a form.
#[component]
fn Buttons(save: &'static str, busy: ReadSignal<bool>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    view! { <div class="toolbar"><button type="submit" class="main" disabled=busy>{ctx.t(save)}</button><button type="button" on:click=move |_| { ctx.leave_contact(); }>{ctx.t("cancel")}</button></div> }
}

#[component]
fn ContactForm(was: Option<Contact>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let typed = RwSignal::new(was.as_ref().map(Typed::of).unwrap_or_default());
    let id = was.map(|c| c.id);
    let books = if id.is_some() { vec![] } else { ctx.cards.data.with_untracked(|d| d.writable().into_iter().cloned().collect::<Vec<_>>()) };
    let book = RwSignal::new(books.first().map(|b| b.url.clone()).unwrap_or_default());
    let (busy, set_busy) = signal(false);
    let title = if id.is_some() { "action_edit_contact" } else { "action_new_contact" };
    let field = move |key: &'static str, read: fn(&Typed) -> String, write: fn(&mut Typed, String)| view! {
        <label class="option"><span>{ctx.t(key)}</span><input type="text" autocomplete="off" spellcheck="false" prop:value=typed.with_untracked(read) on:input=move |ev| typed.update(|t| write(t, event_target_value(&ev)))/></label>
    };
    let save = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() { return; }
        set_busy.set(true);
        let args = json!({ "id": id, "book": book.get_untracked(), "typed": typed.get_untracked() });
        ctx.run(async move {
            let saved = ask::<ContactId>("save_contact", args).await;
            set_busy.try_set(false);
            let id = saved?;
            ctx.load_contacts().await?;
            ctx.cards.form.set(None);
            ctx.cards.at.set(Some(id));
            focus_soon(".cards-list ul");
            ctx.say(ctx.t("contact_saved"));
            Ok(())
        });
    };
    view! {
        <form on:submit=save>
            <h2>{ctx.t(title)}</h2>
            {field("contact_first", |t| t.first.clone(), |t, v| t.first = v)}
            {field("contact_last", |t| t.last.clone(), |t, v| t.last = v)}
            {field("contact_organization", |t| t.organization.clone(), |t, v| t.organization = v)}
            {field("contact_emails", |t| t.emails.clone(), |t, v| t.emails = v)}
            {field("contact_phones", |t| t.phones.clone(), |t, v| t.phones = v)}
            <label class="option"><span>{ctx.t("contact_note")}</span><textarea rows="4" prop:value=typed.with_untracked(|t| t.note.clone()) on:input=move |ev| typed.update(|t| t.note = event_target_value(&ev))></textarea></label>
            {(books.len() > 1).then(|| view! { <label class="option"><span>{ctx.t("contact_book")}</span><select on:change=move |ev| book.set(event_target_value(&ev))>{books.into_iter().map(|b| view! { <option value=b.url>{b.name}</option> }).collect_view()}</select></label> })}
            <Buttons save="save" busy=busy/>
        </form>
    }
}
