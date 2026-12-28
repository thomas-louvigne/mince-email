//! The accounts. The address given, the servers are guessed.

use super::connection::{Password, Try};
use crate::api::ask;
use crate::icons::{icon, ring};
use crate::popup::{Command, Popup};
use crate::state::{Answer, Ctx};
use leptos::prelude::*;
use mince_core::account::{mailboxes, Account, Security, Server};
use mince_core::wire::Suggestion;
use serde_json::json;

#[component]
pub fn Accounts() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    // The account changed, or a new one
    let form = RwSignal::new(None::<Option<Account>>);
    // The new one only sends
    let sending = RwSignal::new(false);
    // The account just saved, its connection working: its name, what is told under it
    let ready = RwSignal::new(None::<(String, String)>);
    Effect::new(move |_| if form.with(Option::is_some) { ready.set(None); });
    Effect::new(move |_| if ctx.adding.get() || ctx.setup.with(|s| s.accounts.is_empty()) && form.with_untracked(Option::is_none) {
        form.set(Some(None));
        ctx.adding.set(false);
        crate::compose::focus_soon(".settings input[type=email]");
    });
    // The contacts are set in the account they come from, else in the first one
    Effect::new(move |_| if ctx.cards.connecting.get() {
        let account = ctx.setup.with_untracked(|s| s.settings.contacts.owner(&s.accounts).or_else(|| mailboxes(&s.accounts).next()).cloned());
        if account.is_none() { ctx.cards.connecting.set(false); }
        form.set(Some(account));
    });
    let list = move || ctx.setup.with(|s| s.accounts.clone()).into_iter().map(|a| {
        let (name, changed, shown) = (a.name.clone(), a.clone(), a.shown());
        let text = ctx.with_values("account_remove", &[("name", &a.name)]);
        view! {
            <div class="option"><span class="named">{ring(ctx, a.name.clone())}<strong>{a.name}</strong>{shown}</span>
                <button on:click=move |_| form.set(Some(Some(changed.clone())))>{ctx.t("change")}</button>
                <button class="danger" on:click=move |_| ctx.popup.set(Some(Popup::Confirm(text.clone(), Command::RemoveAccount(name.clone()))))>{ctx.t("remove")}</button>
            </div>
        }
    }).collect_view();
    move || match form.get() {
        Some(was) => view! { <Form was=was sending=sending.get_untracked() ready=ready close=move || { sending.set(false); form.set(None); }/> }.into_any(),
        None => view! { {move || ready.get().map(|(title, text)| view! { <Ready title=title text=text ready=ready/> })} <Invite/> {list()}
            <div class="toolbar adding"><button class="main" on:click=move |_| form.set(Some(None))>{icon("add")}{ctx.t("account_add")}</button>
            <Show when=move || ctx.setup.with(|s| mailboxes(&s.accounts).next().is_some())>
                <button on:click=move |_| { sending.set(true); form.set(Some(None)); crate::compose::focus_soon(".settings input[type=email]"); }>{icon("add")}{ctx.t("account_add_sender")}</button>
            </Show></div>
            <Show when=move || ctx.setup.with(|s| mailboxes(&s.accounts).next().is_some())><p class="help">{ctx.t("account_help_sender")}</p></Show>
        }.into_any(),
    }
}

/// A line to type a value of the account in.
fn text(ctx: Ctx, account: RwSignal<Account>, key: &'static str, read: fn(&Account) -> String, write: fn(&mut Account, String)) -> impl IntoView {
    view! {
        <label class="option"><span>{ctx.t(key)}</span><input type="text" spellcheck="false" prop:value=move || account.with(read) on:change=move |ev| account.update(|a| write(a, event_target_value(&ev).trim().to_string()))/></label>
    }
}

fn security(ctx: Ctx, account: RwSignal<Account>, key: &'static str, read: fn(&Account) -> Security, write: fn(&mut Account, Security)) -> impl IntoView {
    view! {
        <label class="option"><span>{ctx.t(key)}</span><select on:change=move |ev| account.update(|a| write(a, match event_target_value(&ev).as_str() { "starttls" => Security::StartTls, "none" => Security::None, _ => Security::Tls }))>
            {[(Security::Tls, "tls", "TLS"), (Security::StartTls, "starttls", "STARTTLS"), (Security::None, "none", "—")].map(|(s, id, shown)| view! { <option value=id selected=move || account.with(read) == s>{shown}</option> }).collect_view()}
        </select></label>
    }
}

/// The servers in a few words, beside the title of their fields folded.
fn servers_shown(a: &Account) -> String {
    let smtp = format!("SMTP {}", a.smtp.host);
    if a.smtp.host.is_empty() { String::new() } else if a.only_sends() { smtp } else { format!("IMAP {} · {smtp}", a.imap.host) }
}

/// The servers of the address typed for a new account looked for; `found`: whether they are sure.
fn look_for_servers(ctx: Ctx, account: RwSignal<Account>, email: String, searching: WriteSignal<bool>, found: RwSignal<Option<bool>>) {
    searching.set(true);
    ctx.run(async move {
        let s: Suggestion = ask("suggest_account", json!({ "email": email })).await?;
        // The form is closed, or another address typed meanwhile
        if account.try_with_untracked(|a| a.email != email).unwrap_or(true) { return Ok(()); }
        account.update(|a| *a = Account { name: if a.name.is_empty() { s.account.name.clone() } else { a.name.clone() }, full_name: a.full_name.clone(), signature: a.signature.clone(), inbox_of: a.inbox_of.clone(), ..s.account });
        found.set(Some(s.sure));
        searching.set(false);
        Ok(())
    });
}

/// The servers found for the address, and whether they are sure.
fn servers_found(ctx: Ctx, a: &Account, sure: bool) -> impl IntoView + use<> {
    view! {
        <div class="found-servers" class:error=!sure>{ctx.t(if sure { "account_found" } else { "account_guessed" })}{(!a.only_sends()).then(|| view! { <code>{format!("IMAP {}:{}", a.imap.host, a.imap.port)}</code> })}<code>{format!("SMTP {}:{}", a.smtp.host, a.smtp.port)}</code></div>
    }
}

/// Under the address: its servers being looked for, or found for sure.
#[component]
fn FoundServers(account: RwSignal<Account>, searching: ReadSignal<bool>, found: RwSignal<Option<bool>>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let domain = move || account.with(|a| a.email.rsplit_once('@').map(|(_, d)| d.to_string()).unwrap_or_default());
    view! {
        <div role="status">
            {move || searching.get().then(|| view! { <p class="found-servers">{ctx.with_values("account_searching", &[("domain", &domain())])}</p> })}
            {move || (found.get() == Some(true) && !searching.get()).then(|| account.with(|a| servers_found(ctx, a, true)))}
        </div>
    }
}

/// The account saved once its servers let it in. A new one is told with joy and its
/// contacts looked for; a change only says that it is kept.
async fn save(ctx: Ctx, was: Option<String>, account: Account, password: String, ready: RwSignal<Option<(String, String)>>, close: impl Fn()) -> Answer<()> {
    ask::<()>("save_account", json!({ "was": was, "account": &account, "password": password })).await?;
    let (added, receives) = (was.is_none(), !account.only_sends());
    let text = ctx.with_values(account.ready_note(), &[("email", &account.email)]);
    let name = account.name;
    ctx.say(String::new());
    close();
    if added { ready.set(Some((ctx.with_values("account_ready", &[("name", &name)]), text))); }
    ctx.load_setup().await?;
    ctx.refresh().await?;
    if !added { ctx.succeed(ctx.with_values("account_changed", &[("name", &name)])); }
    if added && receives && ctx.find_contacts(Some(name.clone())).await.is_err() { ctx.say(ctx.with_values("account_added_no_contacts", &[("name", &name)])); }
    Ok(())
}

#[component]
fn Form(was: Option<Account>, sending: bool, ready: RwSignal<Option<(String, String)>>, close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let new = was.is_none();
    let name_was = was.as_ref().map(|a| a.name.clone());
    let inboxes: Vec<String> = ctx.setup.with_untracked(|s| mailboxes(&s.accounts).map(|a| a.name.clone()).filter(|n| name_was.as_ref() != Some(n)).collect());
    let contacts = was.clone().filter(|a| !a.only_sends());
    let account = RwSignal::new(was.unwrap_or_else(|| Account { imap: Server { port: 993, ..Server::default() }, smtp: Server { port: 465, ..Server::default() }, inbox_of: inboxes.first().filter(|_| sending).cloned().unwrap_or_default(), ..Account::default() }));
    let password = RwSignal::new(String::new());
    let (trying, set_trying) = signal(false);
    let (text, security) = (move |k, r, w| text(ctx, account, k, r, w), move |k, r, w| security(ctx, account, k, r, w));
    let only_sends = Memo::new(move |_| account.with(Account::only_sends));
    let found = RwSignal::new(None::<bool>);
    let (searching, set_searching) = signal(false);
    // The servers let in: that they were guessed no longer matters
    let works = RwSignal::new(false);
    let email = move |ev| {
        let email = event_target_value(&ev).trim().to_string();
        account.update(|a| a.email = email.clone());
        works.set(false);
        if new && email.contains('@') { look_for_servers(ctx, account, email, set_searching, found); }
    };
    let was_named = name_was.clone();
    let tests = move || account.with(|a| a.services().iter().map(|s| (s.name(), "test_account", json!({ "service": s, "was": was_named, "account": a, "password": password.get() }))).collect::<Vec<_>>());
    // The cursor leaves the password typed, the servers known: they are tried
    let asked = RwSignal::new(0u32);
    let leave = move || if account.with_untracked(|a| password.with_untracked(|p| a.can_try(p))) { asked.update(|n| *n += 1); };
    let submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if searching.get_untracked() { return; }
        set_trying.set(true);
        ctx.say(ctx.t("account_checking"));
        let (was, account, password) = (name_was.clone(), account.get_untracked(), password.get_untracked());
        ctx.run(async move {
            let saved = save(ctx, was, account, password, ready, close).await;
            set_trying.try_set(false);
            saved
        });
    };
    view! {
        <form on:submit=submit>
            {new.then(|| view! { <p class="help">{ctx.t(if sending { "account_help_sender" } else { "account_help_new" })}</p> })}
            <h3>{ctx.t("account_section_connection")}</h3>
            <label class="option"><span>{ctx.t("account_email")}</span><input type="email" required autofocus prop:value=move || account.with(|a| a.email.clone()) on:change=email/></label>
            <FoundServers account=account searching=searching found=found/>
            <label class="option"><span>{ctx.t(if new { "account_password_new" } else { "account_password" })}</span><Password value=password required=new on_leave=Callback::new(move |()| leave())/></label>
            {move || account.with(Account::note).map(|n| view! { <p class="help">{ctx.t(n)}</p> })}
            <details open=move || sending || found.get() == Some(false)><summary>{ctx.t("account_more")}<span class="servers">{move || account.with(servers_shown)}</span></summary>
            {text("account_login", |a| a.login.clone(), |a, v| a.login = v)}
            <Show when=move || !only_sends.get()>
            {text("account_imap_host", |a| a.imap.host.clone(), |a, v| a.imap.host = v)}
            {text("account_imap_port", |a| a.imap.port.to_string(), |a, v| a.imap.port = v.parse().unwrap_or(0))}
            {security("account_imap_security", |a| a.imap.security, |a, v| a.imap.security = v)}
            </Show>
            {text("account_smtp_host", |a| a.smtp.host.clone(), |a, v| a.smtp.host = v)}
            {text("account_smtp_port", |a| a.smtp.port.to_string(), |a, v| a.smtp.port = v.parse().unwrap_or(0))}
            {security("account_smtp_security", |a| a.smtp.security, |a, v| a.smtp.security = v)}
            </details>
            <Try tests=tests asked=asked on_works=Callback::new(move |()| works.set(true))/>
            <div role="status">{move || (found.get() == Some(false) && !searching.get() && !works.get()).then(|| account.with(|a| servers_found(ctx, a, false)))}</div>
            <h3>{ctx.t("account_section_profile")}</h3>
            {text("account_name", |a| a.name.clone(), |a, v| a.name = v)}
            {text("account_full_name", |a| a.full_name.clone(), |a, v| a.full_name = v)}
            <label class="option"><span>{ctx.t("signature")}</span><select on:change=move |ev| account.update(|a| a.signature = event_target_value(&ev))>
                <option value="" selected=move || account.with(|a| a.signature.is_empty())>{ctx.t("signature_default")}</option>
                {ctx.setup.with_untracked(|s| s.signatures.clone()).into_iter().map(|s| { let file = s.file.clone(); view! { <option value=s.file.clone() selected=move || account.with(|a| a.signature == file)>{s.label().to_string()}</option> } }).collect_view()}
            </select></label>
            {(!inboxes.is_empty()).then(|| view! {
                <label class="option"><span>{ctx.t("account_inbox_of")}</span><select on:change=move |ev| account.update(|a| a.inbox_of = event_target_value(&ev))>
                    <option value="" selected=move || !only_sends.get()>{ctx.t("account_own_inbox")}</option>
                    {inboxes.into_iter().map(|n| { let name = n.clone(); view! { <option value=n.clone() selected=move || account.with(|a| a.inbox_of == name)>{n.clone()}</option> } }).collect_view()}
                </select></label>
            })}
            {contacts.map(|a| view! { <super::contacts::Server account=a/> })}
            <div class="toolbar"><button type="submit" class="main" disabled=move || trying.get() || searching.get()>{ctx.t("save")}</button><button type="button" on:click=move |_| close()>{ctx.t("cancel")}</button></div>
        </form>
    }
}

/// The account ready, told with joy: confetti fall once over the window.
#[component]
fn Ready(title: String, text: String, ready: RwSignal<Option<(String, String)>>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (falling, set_falling) = signal(true);
    set_timeout(move || { set_falling.try_set(false); }, std::time::Duration::from_secs(5));
    const COLOURS: [&str; 6] = ["green", "yellow", "accent", "accent2", "red", "cyan"];
    let pieces = (0..90).map(|i| {
        let r = || js_sys::Math::random();
        let style = format!("left: {:.1}%; background: var(--{}); animation-delay: {:.0}ms; animation-duration: {:.0}ms; --drift: {:.0}px; --turn: {:.0}deg",
            r() * 100.0, COLOURS[i % COLOURS.len()], r() * 900.0, 2200.0 + r() * 1800.0, (r() - 0.5) * 240.0, (r() - 0.5) * 1440.0);
        view! { <i style=style></i> }
    }).collect_view();
    view! {
        <div class="ready" role="status">{icon("check")}<div><strong>{title}</strong><p>{text}</p></div>
            <button type="button" class="tool" aria-label=ctx.t("action_close") title=ctx.t("action_close") on:click=move |_| ready.set(None)>{icon("close")}</button></div>
        <Show when=move || falling.get()><div class="confetti" aria-hidden="true">{pieces.clone()}</div></Show>
    }
}

/// The mails work, the contacts are not connected yet: they are offered.
#[component]
fn Invite() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    view! {
        <Show when=move || ctx.setup.with(|s| !s.settings.contacts.is_set() && mailboxes(&s.accounts).next().is_some())>
            <div class="invite">{icon("open_contacts")}<div><strong>{ctx.t("contacts_invite_title")}</strong><p>{ctx.t("contacts_invite")}</p></div>
                <button type="button" class="main" on:click=move |_| ctx.cards.connecting.set(true)>{ctx.t("contacts_invite_button")}</button></div>
        </Show>
    }
}
