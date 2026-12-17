//! The server of the contacts, under the mail accounts.

use crate::api::ask;
use crate::compose::focus_soon;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::contact::CardServer;
use serde_json::json;

#[component]
pub fn Server() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let now = Memo::new(move |_| ctx.setup.with(|s| s.settings.contacts.clone()));
    move || if ctx.cards.connecting.get() { view! { <Form/> }.into_any() } else {
        let on = now.get().is_set();
        view! { <div class="option contacts-server"><span class="named"><strong>{ctx.t("contacts_section")}</strong>{if on { now.get().url } else { ctx.t("contacts_not_connected") }}</span>
            <button on:click=move |_| ctx.cards.connecting.set(true)>{ctx.t(if on { "change" } else { "contacts_do_connect" })}</button></div> }.into_any()
    }
}

#[component]
fn Form() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let now = ctx.setup.with_untracked(|s| s.settings.contacts.clone());
    let known = now.is_set();
    let server = if known { now } else { ctx.setup.with_untracked(|s| CardServer::guess(&s.accounts)) };
    let (url, login, password) = (RwSignal::new(server.url), RwSignal::new(server.login), RwSignal::new(String::new()));
    let (busy, set_busy) = signal(false);
    focus_soon(".contacts-server input");
    let connect = move |server: CardServer| {
        if busy.get_untracked() { return; }
        set_busy.set(true);
        ctx.say(ctx.t("contacts_connecting"));
        ctx.run(async move {
            let done = ask::<usize>("connect_contacts", json!({ "server": &server, "password": password.get_untracked() })).await;
            set_busy.try_set(false);
            let count = done?;
            ctx.cards.connecting.set(false);
            ctx.contacts_here(count).await?;
            if !server.is_set() { ctx.say(ctx.t("contacts_disconnected")); }
            Ok(())
        });
    };
    let field = move |key: &'static str, kind: &'static str, value: RwSignal<String>, required: bool| view! {
        <label class="option"><span>{ctx.t(key)}</span><input type=kind autocomplete="off" spellcheck="false" required=required prop:value=value on:input=move |ev| value.set(event_target_value(&ev))/></label>
    };
    view! {
        <form class="contacts-server" on:submit=move |ev: web_sys::SubmitEvent| { ev.prevent_default(); connect(CardServer::typed(&url.get_untracked(), &login.get_untracked())); }>
            <h2>{ctx.t("contacts_connect")}</h2>
            <p class="help">{ctx.t("contacts_help")}</p>
            {field("contacts_url", "text", url, true)}
            {field("contacts_login", "text", login, true)}
            {field(if known { "contacts_password_kept" } else { "contacts_password" }, "password", password, !known)}
            <div class="toolbar"><button type="submit" class="main" disabled=busy>{ctx.t("contacts_do_connect")}</button><button type="button" on:click=move |_| ctx.cards.connecting.set(false)>{ctx.t("cancel")}</button>
                {known.then(|| view! { <button type="button" class="danger" on:click=move |_| connect(CardServer::default())>{ctx.t("contacts_disconnect")}</button> })}</div>
        </form>
    }
}
