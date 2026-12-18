//! The signatures: those there are, the one by default, and the form of one.

use crate::api::ask;
use crate::icons::icon;
use crate::popup::{Command, Popup};
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::signature::Signature;
use serde_json::json;

#[component]
pub fn Signatures() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    // The signature changed, or a new one
    let form = RwSignal::new(None::<Option<Signature>>);
    let default = move |file: String| {
        let mut s = ctx.setup.with_untracked(|s| s.settings.clone());
        // Chosen again: none is
        s.signature = if s.signature == file { String::new() } else { file };
        ctx.run(ctx.set_settings(s));
    };
    let list = move || ctx.setup.with(|s| s.signatures.iter().map(|one| (one.clone(), s.settings.signature == one.file)).collect::<Vec<_>>()).into_iter().map(|(s, is_default)| {
        let (file, gone, changed) = (s.file.clone(), s.file.clone(), s.clone());
        let text = ctx.with_values("signature_delete", &[("name", s.label())]);
        view! {
            <div class="option"><span class="named"><strong>{s.label().to_string()}</strong>{s.text.lines().next().unwrap_or_default().to_string()}</span>
                <button aria-pressed=is_default.to_string() on:click=move |_| default(file.clone())>{is_default.then(|| icon("check"))}{ctx.t("signature_default")}</button>
                <button on:click=move |_| form.set(Some(Some(changed.clone())))>{ctx.t("change")}</button>
                <button class="danger" on:click=move |_| ctx.popup.set(Some(Popup::Confirm(text.clone(), Command::DeleteSignature(gone.clone()))))>{ctx.t("remove")}</button>
            </div>
        }
    }).collect_view();
    move || match form.get() {
        Some(was) => view! { <Form was=was close=move || form.set(None)/> }.into_any(),
        None => view! {
            <p class="help">{ctx.t("signature_help")}</p>
            {list}
            <button class="main" on:click=move |_| { form.set(Some(None)); crate::compose::focus_soon(".settings form input"); }>{icon("add")}{ctx.t("signature_add")}</button>
        }.into_any(),
    }
}

#[component]
fn Form(was: Option<Signature>, close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (file, s) = (was.as_ref().map(|s| s.file.clone()), was.unwrap_or_default());
    let (name, text) = (RwSignal::new(s.label().to_string()), RwSignal::new(s.text));
    let submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        let file = file.clone();
        ctx.run(async move {
            ask::<String>("save_signature", json!({ "was": file, "name": name.get_untracked(), "text": text.get_untracked() })).await?;
            ctx.load_setup().await?;
            close();
            ctx.say(ctx.t("signature_saved"));
            Ok(())
        });
    };
    view! {
        <form on:submit=submit>
            <label class="option"><span>{ctx.t("signature_name")}</span><input type="text" required spellcheck="false" prop:value=name on:input=move |ev| name.set(event_target_value(&ev))/></label>
            <label class="option signature-text"><span>{ctx.t("signature_text")}</span><textarea required rows="6" prop:value=text on:input=move |ev| text.set(event_target_value(&ev))></textarea></label>
            <div class="toolbar"><button type="submit" class="main">{ctx.t("save")}</button><button type="button" on:click=move |_| close()>{ctx.t("cancel")}</button></div>
        </form>
    }
}
