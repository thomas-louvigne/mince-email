//! The shortcuts, changed by pressing the new one.

use super::{set, values};
use crate::api::ask;
use crate::icons::icon;
use crate::keys;
use crate::popup::place_label;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::keybindings::{display, Place, PRESETS, SLOTS};
use mince_core::names::fold;
use serde_json::json;

/// The shortcut number `slot` of the action made `to` (none when empty), unless another action has it.
fn bind(ctx: Ctx, place: Place, id: &'static str, slot: usize, to: &str) {
    let mut kb = ctx.setup.with_untracked(|s| s.keybindings.clone());
    kb.set_slot(place, id, slot, to);
    if let Some(other) = kb.taken_by(id) { return ctx.fail_with("shortcut_taken", &ctx.t(&format!("action_{other}"))); }
    ctx.status.set(Default::default());
    // Known at once: the next one changed, before the answer, is added to it
    ctx.setup.update(|s| s.keybindings = kb.clone());
    ctx.run(async move {
        let kept = ask::<()>("set_keybindings", json!({ "keybindings": kb })).await;
        ctx.load_setup().await?;
        kept
    });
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
    // The action and the number of the shortcut waiting for its keys, and those pressed
    let pressed = RwSignal::new(None::<((&'static str, usize), Vec<String>)>);
    let key = move |ev: web_sys::KeyboardEvent, place: Place, id: &'static str, slot: usize| {
        let Some((_, mut keys)) = pressed.get_untracked() else { return };
        ev.prevent_default();
        ev.stop_propagation();
        match keys::token(&ev) {
            None => {}
            Some(t) if t == "Escape" => pressed.set(None),
            Some(t) if t == "Enter" && !keys.is_empty() => { pressed.set(None); bind(ctx, place, id, slot, &keys.join(" ")); }
            Some(t) => { keys.push(t); pressed.set(Some(((id, slot), keys))); }
        }
    };
    // A click elsewhere keeps what was pressed: only Escape gives it up. Also told when the
    // settings close: nothing is left of them then
    let left = move |place: Place, id: &'static str, slot: usize| {
        let Some(Some((_, keys))) = pressed.try_with_untracked(|p| p.clone().filter(|(i, _)| *i == (id, slot))) else { return };
        pressed.set(None);
        if !keys.is_empty() { bind(ctx, place, id, slot, &keys.join(" ")); }
    };
    let vi = Memo::new(move |_| ctx.setup.with(|s| s.keybindings.is_vi()));
    let language = Memo::new(move |_| ctx.language());
    // Not drawn again for a shortcut that changes: the next one may be being pressed
    let rows = move || {
        language.track();
        let (wanted, vi) = (fold(&filter.get()), vi.get());
        untrack(|| {
        Place::ALL.into_iter().filter(|p| *p != Place::Vi || vi).flat_map(|p| p.actions().into_iter().map(move |id| (p, id))).filter_map(|(place, id)| {
            let name = format!("{} · {}", ctx.t(place_label(place)), ctx.t(&format!("action_{id}")));
            let keys = Memo::new(move |_| ctx.setup.with(|s| s.keybindings.tables.table(place).get(id).into_iter().flatten().map(|k| display(k)).collect::<Vec<_>>()));
            if !fold(&name).contains(&wanted) && !fold(&keys.get().join(", ")).contains(&wanted) { return None; }
            let count = Memo::new(move |_| keys.with(Vec::len).max(SLOTS));
            let slots = move || (0..count.get()).map(|slot| {
                let set = move || keys.with(|k| slot < k.len());
                let shown = move || keys.with(|k| k.get(slot).cloned()).unwrap_or_else(|| ctx.t("shortcut_none"));
                let waiting = move || pressed.with(|p| p.as_ref().is_some_and(|(i, _)| *i == (id, slot)));
                let label = move || if waiting() { pressed.with(|p| p.as_ref().map(|(_, k)| format!("{} …", display(&k.join(" "))))).unwrap_or_default() } else { shown() };
                let change = format!("{} {name} ({})", ctx.t("change"), slot + 1);
                let remove = format!("{} {name} ({})", ctx.t("remove"), slot + 1);
                view! {
                    <button class="key" class:waiting=waiting class:none=move || !set() aria-label=change on:click=move |_| pressed.set(Some(((id, slot), vec![]))) on:keydown=move |ev| key(ev, place, id, slot) on:blur=move |_| left(place, id, slot)>{label}</button>
                    <button class="tool" aria-label=remove disabled=move || !set() on:click=move |_| bind(ctx, place, id, slot, "")>{icon("close")}</button>
                }
            }).collect_view();
            Some(view! { <div class="option"><span>{ctx.t(&format!("action_{id}"))}<small>{ctx.t(place_label(place))}</small></span>{slots}</div> })
        }).collect_view()
        })
    };
    view! {
        <Profiles/>
        <p class="help">{move || ctx.t(if pressed.with(Option::is_some) { "press_key_window" } else { "shortcuts_help_window" })}</p>
        <input type="text" class="wide" placeholder=ctx.t("filter") aria-label=ctx.t("filter") on:input=move |ev| set_filter.set(event_target_value(&ev))/>
        {rows}
    }
}
