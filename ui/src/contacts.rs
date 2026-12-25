//! The tab of the contacts: their list, the one chosen, and the forms in its place.

mod import;

use crate::api::ask;
use crate::compose::focus_soon;
use crate::icons::icon;
use crate::popup::{Command, Popup};
use crate::state::{Answer, Ctx};
use crate::proposed::{Proposals, Proposed};
use leptos::prelude::*;
use std::sync::Arc;
use mince_core::compose::Draft;
use mince_core::contact::label_field::{completed, suggestions};
use mince_core::contact::labels::{grouped, place, plain, Row, Spot};
use mince_core::contact::{kind_text, Contact, ContactId, Contacts, ImportFile, Labeled, Place, Typed};
use mince_core::keybindings::{AppAction, ContactAction};
use mince_core::tabs::Kind;
use mince_core::wire::Setup;
use mince_core::Settings;
use serde_json::json;
use std::collections::BTreeSet;

/// What the tab shows, kept while another is in front.
#[derive(Clone, Copy)]
pub struct Cards {
    data: RwSignal<Contacts>,
    filter: RwSignal<String>,
    at: RwSignal<Option<Spot>>,
    /// The labels whose contacts are shown.
    open: RwSignal<BTreeSet<String>>,
    /// The contact changed, or a new one, in place of the one chosen.
    form: RwSignal<Option<Option<Contact>>>,
    /// The file to import, in the same place, and whether it is being imported.
    import: RwSignal<Option<ImportFile>>,
    pub importing: RwSignal<bool>,
    /// The form of the server is asked for, in the settings.
    pub connecting: RwSignal<bool>,
    /// The login of the mails was tried: once is enough.
    tried: StoredValue<bool>,
    /// The lines of the list, with the contacts of the filter: it opens every label.
    rows: Memo<Vec<Row<Contact>>>,
}

impl Cards {
    pub fn new(setup: RwSignal<Setup>) -> Self {
        let (data, filter, open) = (RwSignal::new(Contacts::default()), RwSignal::new(String::new()), RwSignal::new(BTreeSet::new()));
        let by_label = Memo::new(move |_| setup.with(|s| s.settings.contacts_by_label));
        let rows = Memo::new(move |_| data.with(|d| filter.with(|f| {
            let found: Vec<&Contact> = d.all.iter().filter(|c| c.fits(f)).collect();
            let rows = if by_label.get() { open.with(|o| grouped(&found, f.is_empty().then_some(o))) } else { plain(&found) };
            rows.into_iter().map(Row::owned).collect()
        })));
        Self { data, filter, rows, open, at: RwSignal::new(None), form: RwSignal::new(None), import: RwSignal::new(None), importing: RwSignal::new(false), connecting: RwSignal::new(false), tried: StoredValue::new(false) }
    }

    /// What `f` finds in all of them.
    pub fn proposed<T>(&self, f: impl FnOnce(&[Contact]) -> T) -> T { self.data.with_untracked(|d| f(&d.all)) }

    /// The place in the list of what is chosen, else the first line.
    fn place(&self) -> usize { let looked_for = self.filter.with(|f| !f.is_empty()); self.at.with(|at| self.rows.with(|r| place(r, at.as_ref(), looked_for))) }

    fn spot(&self) -> Option<Spot> { let at = self.place(); self.rows.with(|r| r.get(at).map(Row::spot)) }

    fn current(&self) -> Option<Contact> { let at = self.place(); self.rows.with(|r| r.get(at).and_then(|r| r.contact().cloned())) }

    /// The contact just saved, its label open.
    fn show(&self, id: ContactId) {
        let label = self.data.with_untracked(|d| d.all.iter().find(|c| c.id == id).and_then(|c| c.labels.first().cloned())).unwrap_or_default();
        self.open.update(|o| { o.insert(label); });
        self.at.set(Some((String::new(), Some(id))));
    }

    /// The contacts of `label` folded or shown.
    fn turn(&self, label: String) {
        self.at.set(Some((label.clone(), None)));
        if self.filter.with_untracked(String::is_empty) { self.open.update(|o| if !o.remove(&label) { o.insert(label); }); }
    }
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
        let last = self.cards.rows.with_untracked(Vec::len).saturating_sub(1) as isize;
        let to = (untrack(|| self.cards.place()) as isize).saturating_add(n).clamp(0, last) as usize;
        self.cards.at.set(self.cards.rows.with_untracked(|r| r.get(to).map(Row::spot)));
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
            ContactAction::Write => if let Some((label, None)) = untrack(|| cards.spot()) { cards.turn(label) } else if let Some(c) = here {
                match c.emails.first() { Some(e) => self.write_to(c.recipient(&e.value)), None => self.fail_with("error_contact_no_email", "") }
            },
            ContactAction::ByLabel => {
                let s = self.setup.with_untracked(|s| Settings { contacts_by_label: !s.settings.contacts_by_label, ..s.settings.clone() });
                // Under the labels, from the first one
                if s.contacts_by_label { cards.at.set(None); }
                self.run(self.set_settings(s));
            }
            ContactAction::Import if cards.data.with_untracked(|d| d.server.is_set()) => return self.choose_import(),
            ContactAction::New if cards.data.with_untracked(|d| d.server.is_set()) => {
                if cards.data.with_untracked(|d| d.writable().is_empty()) { return self.fail_with("error_book_locked", ""); }
                cards.form.set(Some(None));
            }
            ContactAction::New | ContactAction::Import | ContactAction::Server => { cards.connecting.set(true); return self.open_settings(false); }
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
        if self.cards.import.with_untracked(Option::is_some) { if !self.cards.importing.get_untracked() { self.cards.import.set(None); } }
        else if self.cards.form.with_untracked(Option::is_some) { self.cards.form.set(None); }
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
    let chosen = Memo::new(move |_| cards.spot());
    let by_label = move || ctx.setup.with(|s| s.settings.contacts_by_label);
    let filter_key = move |ev: web_sys::KeyboardEvent| {
        match ev.key().as_str() { "ArrowDown" => ctx.step_contact(1), "ArrowUp" => ctx.step_contact(-1), "Enter" => focus_soon(".cards-list ul"), _ => return }
        ev.prevent_default();
    };
    let shown = move || if let Some(file) = cards.import.get() { view! { <import::Import file=file/> }.into_any() } else { match cards.form.get() {
        Some(was) => view! { <ContactForm was=was/> }.into_any(),
        None => match cards.current() {
            Some(c) => view! { <Card contact=c/> }.into_any(),
            None if cards.data.with(|d| d.server.is_set()) => view! { <p class="empty">{ctx.t("contacts_choose")}</p> }.into_any(),
            None => view! { <div class="empty"><p>{ctx.t("contacts_connect")}</p><button class="main" on:click=move |_| ctx.contact(ContactAction::Server)>{ctx.t("contacts_do_connect")}</button></div> }.into_any(),
        },
    } };
    view! {
        <main class="contacts">
            <section class="cards-list">
                <header><h2>{move || ctx.t("action_open_contacts")}</h2><div class="tools">
                    {tool("sync", "sync", |c| crate::actions::app(c, AppAction::Sync))}
                    <button class="tool" class:on=by_label aria-pressed=move || by_label().to_string() aria-label=move || ctx.t("action_contacts_by_label") title=move || format!("{} ({})", ctx.t("action_contacts_by_label"), ctx.shortcut("contacts_by_label")) on:click=move |_| ctx.contact(ContactAction::ByLabel)>{icon("tag_mail")}</button>
                    {tool("import_contacts", "import", |c| c.contact(ContactAction::Import))}
                    {tool("contact_server", "open_settings", |c| c.contact(ContactAction::Server))}
                    {tool("new_contact", "add", |c| c.contact(ContactAction::New))}
                </div></header>
                <input type="search" aria-label=move || ctx.t("action_find_contact") placeholder=move || ctx.t("action_find_contact") prop:value=cards.filter on:input=move |ev| cards.filter.set(event_target_value(&ev)) on:keydown=filter_key/>
                <ul role="listbox" tabindex="0" aria-label=move || ctx.t("action_open_contacts")>
                    <For each=move || cards.rows.get() key=|r| r.clone() let:row>
                        {
                            let (spot, here) = (row.spot(), row.spot());
                            let selected = move || chosen.with(|at| at.as_ref() == Some(&here)).to_string();
                            match row {
                                Row::Label { label, count, open } => {
                                    let name = if label.is_empty() { ctx.t("contacts_no_label") } else { label.clone() };
                                    view! { <li role="option" class="label" class:open=open aria-selected=selected on:click=move |_| { cards.form.set(None); cards.turn(label.clone()); }>{icon("fold")}<strong>{name}</strong><span>{count}</span></li> }.into_any()
                                }
                                Row::Contact { contact: c, .. } => view! { <li role="option" aria-selected=selected on:click=move |_| { cards.form.set(None); cards.at.set(Some(spot.clone())); }>
                                    <strong>{c.shown().to_string()}</strong><span>{c.detail().to_string()}</span>
                                </li> }.into_any(),
                            }
                        }
                    </For>
                </ul>
                {move || (cards.rows.with(Vec::is_empty) && cards.data.with(|d| d.server.is_set())).then(|| view! { <p class="empty">{ctx.t("contacts_none")}</p> })}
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
    let websites = c.websites.iter().map(|w| row("contact_website", kind(w), text(w))).collect_view();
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
            {emails}{phones}{websites}{addresses}
            {(!c.nickname.is_empty()).then(|| row("contact_nickname", String::new(), c.nickname.clone().into_any()))}
            {(!c.job.is_empty()).then(|| row("contact_job", String::new(), c.job.clone().into_any()))}
            {(!c.birthday.is_empty()).then(|| row("contact_birthday", String::new(), c.birthday.clone().into_any()))}
            {(!c.note.is_empty()).then(|| row("contact_note", String::new(), c.note.clone().into_any()))}
            {(!c.labels.is_empty()).then(|| row("contact_labels", String::new(), c.labels.join(", ").into_any()))}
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

/// The addresses in their parts, and a button for one more; one emptied is taken away.
#[component]
fn Places(typed: RwSignal<Typed>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let count = Memo::new(move |_| typed.with(|t| t.places.len()));
    let part = move |at: usize, i: usize| view! {
        <label class="option"><span>{ctx.t(Place::NAMES[i])}</span><input type="text" autocomplete="off" spellcheck="false" prop:value=typed.with_untracked(|t| t.places.get(at).map(|p| p.parts()[i].to_string()))
            on:input=move |ev| typed.update(|t| if let Some(p) = t.places.get_mut(at) { *p.parts_mut()[i] = event_target_value(&ev); })/></label>
    };
    let add = move |_| { typed.update(|t| t.places.push(Place::default())); focus_soon(".card-shown .place:last-of-type input"); };
    view! {
        <div>{move || (0..count.get()).map(|at| view! { <div class="place">{(0..Place::NAMES.len()).map(|i| part(at, i)).collect_view()}</div> }).collect_view()}</div>
        <button type="button" class="add-place" on:click=add>{ctx.t("contact_add_address")}</button>
    }
}

#[component]
fn ContactForm(was: Option<Contact>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let typed = RwSignal::new(was.as_ref().map(Typed::of).unwrap_or_default());
    let id = was.map(|c| c.id);
    let books = if id.is_some() { vec![] } else { ctx.cards.data.with_untracked(|d| d.writable().into_iter().cloned().collect::<Vec<_>>()) };
    let book = RwSignal::new(books.first().map(|b| b.url.clone()).unwrap_or_default());
    let (busy, set_busy) = signal(false);
    let labels = Memo::new(move |_| typed.with(|t| t.labels.clone()));
    // None chosen: a new label may begin like another
    let in_use = Proposals { find: Arc::new(move |v| ctx.cards.proposed(|all| suggestions(all, v))), completed, is_chosen: |_| false, at_once: true };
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
            ctx.cards.show(id);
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
            {field("contact_nickname", |t| t.nickname.clone(), |t, v| t.nickname = v)}
            {field("contact_organization", |t| t.organization.clone(), |t, v| t.organization = v)}
            {field("contact_job", |t| t.job.clone(), |t, v| t.job = v)}
            {field("contact_emails", |t| t.emails.clone(), |t, v| t.emails = v)}
            {field("contact_phones", |t| t.phones.clone(), |t, v| t.phones = v)}
            {field("contact_websites", |t| t.websites.clone(), |t, v| t.websites = v)}
            {field("contact_birthday_typed", |t| t.birthday.clone(), |t, v| t.birthday = v)}
            <Proposed key="contact_labels_typed" line="option" list="labels_in_use" value=labels put=Callback::new(move |v| typed.update(|t| t.labels = v)) with=in_use tab=|_| {}/>
            <Places typed=typed/>
            <label class="option"><span>{ctx.t("contact_note")}</span><textarea rows="4" prop:value=typed.with_untracked(|t| t.note.clone()) on:input=move |ev| typed.update(|t| t.note = event_target_value(&ev))></textarea></label>
            {(books.len() > 1).then(|| view! { <label class="option"><span>{ctx.t("contact_book")}</span><select on:change=move |ev| book.set(event_target_value(&ev))>{books.into_iter().map(|b| view! { <option value=b.url>{b.name}</option> }).collect_view()}</select></label> })}
            <Buttons save="save" busy=busy/>
        </form>
    }
}
