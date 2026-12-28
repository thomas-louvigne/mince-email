//! What the forms of the servers share: the password, that can be seen, and the
//! connections tried.

use crate::api::ask;
use crate::icons::icon;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::wire::Failure;
use serde_json::Value;
use wasm_bindgen::JsCast;

#[component]
pub fn Password(value: RwSignal<String>, #[prop(optional)] required: bool, /** What its keys do besides. */ #[prop(optional, into)] on_key: Option<Callback<web_sys::KeyboardEvent>>,
    /** What is done when the cursor leaves it, not for its eye. */ #[prop(optional, into)] on_leave: Option<Callback<()>>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (seen, set_seen) = signal(false);
    let says = move || ctx.t(if seen.get() { "password_hide" } else { "password_show" });
    let leave = move |ev: web_sys::FocusEvent| {
        // The form closed takes the cursor away too, with nothing left to do
        if seen.is_disposed() { return; }
        let within = |n: &web_sys::Node| ev.related_target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()).is_some_and(|to| n.contains(Some(&to)));
        let stays = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()).is_some_and(|n| within(&n));
        if let (false, Some(f)) = (stays, on_leave) { f.run(()); }
    };
    view! {
        <span class="password" on:focusout=leave><input type=move || if seen.get() { "text" } else { "password" } required=required autocomplete="off" spellcheck="false" prop:value=value on:input=move |ev| value.set(event_target_value(&ev)) on:keydown=move |ev| if let Some(f) = on_key { f.run(ev); }/>
            <button type="button" class="tool" aria-pressed=move || seen.get().to_string() aria-label=says title=says on:click=move |_| set_seen.update(|s| *s = !*s)>{icon("eye")}</button></span>
    }
}

/// A server to try: its name, the command that tries it, what this one is given.
pub type Test = (&'static str, &'static str, Value);

/// The button that tries the servers of `tests`, and what each of them said.
#[component]
pub fn Try(#[prop(into)] tests: Callback<(), Vec<Test>>, /** Each change of it tries them too. */ #[prop(optional, into)] asked: Option<Signal<u32>>,
    /** What is done once they all let in. */ #[prop(optional, into)] on_works: Option<Callback<()>>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    // Without an answer yet: none
    let tried = RwSignal::new(Vec::<(&'static str, Option<Result<(), Failure>>)>::new());
    // Something else is typed: what was said is no longer true
    Effect::new(move |was: Option<()>| { tests.run(()); if was.is_some() { tried.set(vec![]); } });
    let start = move || {
        let all = untrack(|| tests.run(()));
        tried.set(all.iter().map(|(name, ..)| (*name, None)).collect());
        for test in all {
            ctx.run(async move {
                let said = ask::<()>(test.1, test.2.clone()).await;
                // The form is closed, or changed meanwhile
                if tried.is_disposed() || !untrack(|| tests.run(())).contains(&test) { return Ok(()); }
                tried.update(|t| if let Some(t) = t.iter_mut().find(|t| t.0 == test.0) { t.1 = Some(said); });
                if let (true, Some(f)) = (tried.with_untracked(|t| t.iter().all(|(_, said)| matches!(said, Some(Ok(()))))), on_works) { f.run(()); }
                Ok(())
            });
        }
    };
    let waiting = move || tried.with(|t| t.iter().any(|(_, said)| said.is_none()));
    if let Some(asked) = asked { Effect::new(move |was: Option<()>| { asked.track(); if was.is_some() && !untrack(waiting) { start(); } }); }
    view! {
        <div class="try"><button type="button" disabled=waiting on:click=move |_| start()>{ctx.t("connection_test")}</button><p class="help">{ctx.t("connection_test_help")}</p>
            <div role="status">{move || tried.get().into_iter().map(|(name, said)| {
                let (class, sign, text) = match said {
                    None => ("", None, ctx.t("account_checking")),
                    Some(Ok(())) => ("good", Some("check"), ctx.t("connection_works")),
                    Some(Err(e)) => ("bad", Some("close"), ctx.with_values(&e.key, &[("detail", &e.detail)])),
                };
                view! { <p class=class>{sign.map(icon)}<strong>{name}</strong><span>{text}</span></p> }
            }).collect_view()}</div></div>
    }
}
