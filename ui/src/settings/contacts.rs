//! The server of the contacts, in the form of a mail account.

use super::connection::{Password, Try};
use crate::api::ask;
use crate::compose::focus_soon;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::account::Account;
use mince_core::contact::CardServer;
use serde_json::json;

#[component]
pub fn Server(account: Account) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let name = account.name.clone();
    // The account the contacts come from now
    let owner = Memo::new(move |_| ctx.setup.with(|s| s.settings.contacts.owner(&s.accounts).map(|a| a.name.clone())));
    let here = Memo::new(move |_| owner.with(|o| o.as_ref() == Some(&name)));
    let server = if here.get_untracked() { ctx.setup.with_untracked(|s| s.settings.contacts.clone()) } else { CardServer::proposed(&account) };
    let (url, login, password) = (RwSignal::new(server.url), RwSignal::new(server.login), RwSignal::new(String::new()));
    let (busy, set_busy) = signal(false);
    let asked = ctx.cards.connecting.get_untracked();
    if asked { ctx.cards.connecting.set(false); focus_soon(".contacts-server input"); }
    let connect = move |server: CardServer| {
        if busy.get_untracked() { return; }
        set_busy.set(true);
        ctx.say(ctx.t("contacts_connecting"));
        ctx.run(async move {
            let done = ask::<usize>("connect_contacts", json!({ "server": &server, "password": password.get_untracked() })).await;
            set_busy.try_set(false);
            ctx.contacts_here(done?).await?;
            if !server.is_set() { ctx.say(ctx.t("contacts_disconnected")); }
            Ok(())
        });
    };
    let typed = StoredValue::new(account);
    let go = move || connect(typed.with_value(|a| CardServer::typed_in(a, &url.get_untracked(), &login.get_untracked())));
    let tests = move || vec![("CardDAV", "test_contacts", json!({ "server": typed.with_value(|a| CardServer::typed_in(a, &url.get(), &login.get())), "password": password.get() }))];
    // Enter would save the account, whose form this is in
    let enter = move |ev: web_sys::KeyboardEvent| if ev.key() == "Enter" { ev.prevent_default(); go(); };
    let field = move |key: &'static str, value: RwSignal<String>| view! {
        <label class="option"><span>{ctx.t(key)}</span><input type="text" autocomplete="off" spellcheck="false" prop:value=value on:input=move |ev| value.set(event_target_value(&ev)) on:keydown=enter/></label>
    };
    view! {
        <details class="contacts-server" open=asked || here.get_untracked()><summary>{ctx.t("contacts_section")}</summary>
            <p class="help">{ctx.t("contacts_help")}</p>
            {move || owner.get().filter(|_| !here.get()).map(|name| view! { <p class="help">{ctx.with_values("contacts_replace", &[("name", &name)])}</p> })}
            {field("contacts_url", url)}
            {field("contacts_login", login)}
            <label class="option"><span>{move || ctx.t(if here.get() { "contacts_password_kept" } else { "contacts_password_mail" })}</span><Password value=password on_key=Callback::new(enter)/></label>
            <Try tests=tests/>
            <div class="toolbar"><button type="button" disabled=busy on:click=move |_| go()>{ctx.t("contacts_do_connect")}</button>
                <Show when=move || here.get()><button type="button" class="danger" on:click=move |_| connect(CardServer::default())>{ctx.t("contacts_disconnect")}</button></Show></div>
        </details>
    }
}
