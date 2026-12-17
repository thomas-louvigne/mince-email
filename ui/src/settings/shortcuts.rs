//! The shortcuts, changed by pressing the new one.

use super::{set, values};
use crate::api::ask;
use crate::icons::icon;
use crate::keys;
use crate::popup::place_label;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::keybindings::{display, Place, PRESETS};
use mince_core::names::fold;
use serde_json::json;

/// The action given the shortcuts `to`, unless another one has them.
fn bind(ctx: Ctx, place: Place, id: &'static str, to: Vec<String>) {
    let mut kb = ctx.setup.with_untracked(|s| s.keybindings.clone());
    kb.tables.table_mut(place).insert(id.into(), to);
    if let Some(other) = kb.taken_by(id) { return ctx.fail_with("shortcut_taken", &ctx.t(&format!("action_{other}"))); }
    ctx.status.set(Default::default());
    ctx.run(async move { ask::<()>("set_keybindings", json!({ "keybindings": kb })).await?; ctx.load_setup().await });
}

/// The profile of shortcuts, with what each one is like.
#[component]
pub fn Profiles() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let in_use = Memo::new(move |_| ctx.setup.with(|s| s.settings.keybindings.clone()));
    let card = move |name: String| {
        let chosen = in_use.get() == name;
        let built_in = PRESETS.contains(&name.as_str());
        let label = if built_in { ctx.t(&format!("profile_{name}")) } else { name.clone() };
        let help = built_in.then(|| view! { <small>{ctx.t(&format!("profile_{name}_help"))}</small> });
        view! { <button class="card" role="radio" aria-checked=chosen.to_string() on:click=move |_| set(ctx, "keybindings", &name)><strong>{label}</strong>{help}</button> }
    };
    view! { <div class="cards" role="radiogroup" aria-label=move || ctx.t("option_keybindings")>{move || values(ctx, "keybindings").into_iter().map(card).collect_view()}</div> }
}

#[component]
pub fn Shortcuts() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (filter, set_filter) = signal(String::new());
    // The action waiting for its keys, and those pressed
    let pressed = RwSignal::new(None::<(&'static str, Vec<String>)>);
    let key = move |ev: web_sys::KeyboardEvent, place: Place, id: &'static str| {
        let Some((_, mut keys)) = pressed.get_untracked() else { return };
        ev.prevent_default();
        ev.stop_propagation();
        match keys::token(&ev) {
            None => {}
            Some(t) if t == "Escape" => pressed.set(None),
            Some(t) if t == "Enter" && !keys.is_empty() => { pressed.set(None); bind(ctx, place, id, vec![keys.join(" ")]); }
            Some(t) => { keys.push(t); pressed.set(Some((id, keys))); }
        }
    };
    // Also told when the settings close: nothing is left of them then
    let left = move |id: &'static str| if pressed.try_with_untracked(|p| p.as_ref().is_some_and(|(i, _)| *i == id)) == Some(true) { pressed.set(None); };
    let rows = move || {
        let wanted = fold(&filter.get());
        let vi = ctx.setup.with(|s| s.keybindings.is_vi());
        Place::ALL.into_iter().filter(|p| *p != Place::Vi || vi).flat_map(|p| p.actions().into_iter().map(move |id| (p, id))).filter_map(|(place, id)| {
            let name = format!("{} · {}", ctx.t(place_label(place)), ctx.t(&format!("action_{id}")));
            let keys = ctx.setup.with(|s| s.keybindings.tables.table(place).get(id).into_iter().flatten().map(|k| display(k)).collect::<Vec<_>>().join(", "));
            if !fold(&name).contains(&wanted) && !fold(&keys).contains(&wanted) { return None; }
            let shown = if keys.is_empty() { ctx.t("shortcut_none") } else { keys };
            let waiting = move || pressed.with(|p| p.as_ref().is_some_and(|(i, _)| *i == id));
            let label = move || if waiting() { pressed.with(|p| p.as_ref().map(|(_, k)| format!("{} …", display(&k.join(" "))))).unwrap_or_default() } else { shown.clone() };
            let change = format!("{} {name}", ctx.t("change"));
            let remove = format!("{} {name}", ctx.t("remove"));
            Some(view! {
                <div class="option"><span>{ctx.t(&format!("action_{id}"))}<small>{ctx.t(place_label(place))}</small></span>
                    <button class="key" class:waiting=waiting aria-label=change on:click=move |_| pressed.set(Some((id, vec![]))) on:keydown=move |ev| key(ev, place, id) on:blur=move |_| left(id)>{label}</button>
                    <button class="tool" aria-label=remove on:click=move |_| bind(ctx, place, id, vec![])>{icon("close")}</button>
                </div>
            })
        }).collect_view()
    };
    view! {
        <Profiles/>
        <p class="help">{move || ctx.t(if pressed.with(Option::is_some) { "press_key" } else { "shortcuts_help_window" })}</p>
        <input type="text" class="wide" placeholder=ctx.t("filter") aria-label=ctx.t("filter") on:input=move |ev| set_filter.set(event_target_value(&ev))/>
        {rows}
    }
}
