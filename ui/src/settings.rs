//! The settings: the accounts, the preferences, the shortcuts, the frames and the
//! colours, each in its tab. A change is kept at once.

use crate::icons::icon;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::options::{self, Kind, Opt};
use mince_core::wire::ConfigFile;

mod accounts;
mod contacts;
mod connection;
mod look;
mod rules;
pub mod shortcuts;
mod signatures;

const TABS: [&str; 7] = ["settings_accounts", "settings_options", "settings_shortcuts", "settings_layout", "settings_theme", "settings_signatures", "settings_rules"];

#[component]
pub fn Settings() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (tab, set_tab) = signal(0usize);
    let content = move || match tab.get() {
        0 => view! { <accounts::Accounts/> }.into_any(),
        1 => view! { <Options/> }.into_any(),
        2 => view! { <shortcuts::Shortcuts/> }.into_any(),
        3 => view! { <look::Frames/> }.into_any(),
        4 => view! { <look::Themes/> }.into_any(),
        6 => view! { <rules::Rules/> }.into_any(),
        _ => view! { <signatures::Signatures/> }.into_any(),
    };
    // What the tab shows is a file, that may be changed by hand too
    let file = move || match tab.get() { 0 => ConfigFile::Accounts, 2 => ConfigFile::Keybindings, 4 => ConfigFile::Theme, 6 => ConfigFile::Rules, _ => ConfigFile::Settings };
    // Already there, its form just opened stays
    Effect::new(move |_| if (ctx.adding.get() || ctx.cards.connecting.get()) && tab.get_untracked() != 0 { set_tab.set(0); });
    view! {
        <section class="settings">
        <div class="tabs" role="tablist">
            {TABS.into_iter().enumerate().map(|(i, key)| view! { <button role="tab" aria-selected=move || (tab.get() == i).to_string() on:click=move |_| set_tab.set(i)>{move || ctx.t(key)}</button> }).collect_view()}
        </div>
        <div class="panel" role="tabpanel">{content}</div>
        // The signatures are files of the synced folder
        <div class="file" hidden=move || tab.get() == 5><button on:click=move |_| ctx.run(ctx.edit_file(file()))>{icon("edit")}{move || ctx.t("edit_file")}</button><span>{move || ctx.t("edit_file_help")}</span></div>
        </section>
    }
}

/// The option `id` set to `value`; shown again as it was when it can't be.
fn set(ctx: Ctx, id: &str, value: &str) {
    let mut s = ctx.setup.with_untracked(|s| s.settings.clone());
    ctx.status.set(Default::default());
    if options::set(&mut s, id, value) { ctx.run(ctx.set_settings(s)); } else { ctx.setup.update(|_| ()); }
}

/// The values of the option `id`, to choose from.
fn values(ctx: Ctx, id: &str) -> Vec<String> {
    let all = ctx.setup.with(|s| options::all(&s.settings, &s.own));
    all.into_iter().find(|o| o.id == id).map(|o| match o.kind { Kind::Choice(v) => v, _ => vec![] }).unwrap_or_default()
}

#[component]
fn Options() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    // The theme and the profile have their own tabs
    let all = Memo::new(move |_| ctx.setup.with(|s| options::all(&s.settings, &s.own)));
    let set = move |id: &'static str, value: String| set(ctx, id, &value);
    let control = move |o: Opt| {
        let id = o.id;
        match o.kind {
            Kind::Switch => view! { <input type="checkbox" prop:checked=o.value == "true" on:change=move |ev| set(id, event_target_checked(&ev).to_string())/> }.into_any(),
            Kind::Choice(values) => view! {
                <select on:change=move |ev| set(id, event_target_value(&ev))>
                    {values.into_iter().map(|v| { let selected = v == o.value; let shown = if v.is_empty() { ctx.t("of_system") } else { v.clone() }; view! { <option value=v selected=selected>{shown}</option> } }).collect_view()}
                </select>
            }.into_any(),
            Kind::Number => view! { <input type="number" min="0" prop:value=o.value on:change=move |ev| set(id, event_target_value(&ev))/> }.into_any(),
            Kind::File(which) => view! { <button on:click=move |_| ctx.run(ctx.edit_file(which))>{icon("edit")}{ctx.t("edit_file")}</button> }.into_any(),
            Kind::Text => view! { <input type="text" prop:value=o.value on:change=move |ev| set(id, event_target_value(&ev))/> }.into_any(),
        }
    };
    view! { {move || all.get().into_iter().filter(|o| !matches!(o.id, "theme" | "keybindings")).map(|o| view! { <label class="option"><span>{ctx.t(&format!("option_{}", o.id))}</span>{control(o)}</label> }).collect_view()} }
}
