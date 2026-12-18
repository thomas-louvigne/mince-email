//! The look of the window: the places of the frames, the colours of the theme.

use super::{set, values};
use crate::api::ask;
use crate::icons::icon;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::layout::{Column, Move};
use mince_core::theme::{colors, hex6, set_color};
use mince_core::{Frame, Layout};
use serde_json::json;

#[component]
pub fn Frames() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let change = move |f: &dyn Fn(&mut Layout)| {
        let mut s = ctx.setup.with_untracked(|s| s.settings.clone());
        f(&mut s.layout);
        ctx.run(ctx.set_settings(s));
    };
    let layout = Memo::new(move |_| ctx.setup.with(|s| s.settings.layout.clone()));
    let row = move |f: Frame, hidden: bool| {
        let name = ctx.t(f.label());
        let arrow = |how: Move, sign: &'static str, key: &str| view! { <button class="tool" aria-label=format!("{name} : {}", ctx.t(key)) on:click=move |_| change(&|l| l.move_frame(f, how))>{icon(sign)}</button> };
        let arrows = [arrow(Move::Before, "left", "to_left"), arrow(Move::Up, "up", "to_up"), arrow(Move::Down, "down", "to_down"), arrow(Move::After, "right", "to_right")];
        view! { <div class="option"><label><input type="checkbox" prop:checked=!hidden on:change=move |_| change(&|l| l.toggle(f))/>{name.clone()}</label><span class="arrows">{arrows.collect_view()}</span></div> }
    };
    view! {
        <p class="help">{move || ctx.t("layout_help_window")}</p>
        <div class="three">{move || Column::ALL.into_iter().map(|c| {
            let l = layout.get();
            let title = ctx.t(match c { Column::Left => "column_left", Column::Middle => "column_middle", Column::Right => "column_right" });
            view! { <div><h3>{title}</h3>{l.column(c).iter().map(|f| row(*f, l.hidden.contains(f))).collect_view()}</div> }
        }).collect_view()}</div>
        <button on:click=move |_| change(&|l| *l = Layout::usual())>{move || ctx.t("layout_reset")}</button>
    }
}

/// The themes built in, to be seen before they are chosen.
const CSS: [(&str, &str); 7] = [
    ("metro", include_str!("../../../app/themes/metro.css")), ("day", include_str!("../../../app/themes/day.css")), ("night", include_str!("../../../app/themes/night.css")),
    ("paper", include_str!("../../../app/themes/paper.css")), ("fjord", include_str!("../../../app/themes/fjord.css")), ("contrast", include_str!("../../../app/themes/contrast.css")),
    ("dracula", include_str!("../../../app/themes/dracula.css")),
];

/// The theme, chosen among pictures of the window; under them, its colours:
/// changed, they go to a theme of the user's.
#[component]
pub fn Themes() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let css = Memo::new(move |_| ctx.setup.with(|s| s.theme.clone()));
    let set_colour = move |name: String, value: String| ctx.run(async move {
        ask::<()>("set_theme", json!({ "css": set_color(&css.get_untracked(), &name, &value) })).await?;
        ctx.load_setup().await
    });
    let in_use = Memo::new(move |_| ctx.setup.with(|s| s.settings.theme.clone()));
    let card = move |name: String| {
        let built_in = CSS.iter().find(|(n, _)| *n == name).map(|(_, css)| *css);
        let chosen = in_use.get() == name;
        // The colours of a theme of the user's are only known once it is in use
        let picture = built_in.map(str::to_string).or_else(|| chosen.then(|| css.get())).map(|css| {
            let style: String = colors(&css).iter().map(|(n, v)| format!("--{n}: {v};")).collect();
            view! { <span class="picture" style=style><i></i><i></i><i></i><i></i></span> }
        });
        let label = if built_in.is_some() { ctx.t(&format!("theme_{name}")) } else { name.clone() };
        view! { <button class="card" role="radio" aria-checked=chosen.to_string() on:click=move |_| set(ctx, "theme", &name)>{picture}<strong>{label}</strong></button> }
    };
    view! {
        <div class="cards" role="radiogroup" aria-label=move || ctx.t("option_theme")>{move || values(ctx, "theme").into_iter().map(card).collect_view()}</div>
        <h3>{move || ctx.t("colours")}</h3>
        <p class="help">{move || ctx.t("theme_help")}</p>
        <div class="colours">{move || css.with(|css| colors(css)).into_iter().filter_map(|(name, value)| Some((name, hex6(&value)?))).map(|(name, value)| {
            let label = ctx.t(&format!("colour_{}", name.replace('-', "_")));
            view! { <label class="option"><span>{label}</span><input type="color" prop:value=value on:change=move |ev| set_colour(name.clone(), event_target_value(&ev))/></label> }
        }).collect_view()}</div>
    }
}
