//! What the window shows before there is an account.

use crate::icons::icon;
use crate::settings::shortcuts::Profiles;
use crate::state::Ctx;
use leptos::prelude::*;

#[component]
pub fn Welcome() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    view! {
        <section class="welcome">
            <h1>{move || ctx.t("welcome")}</h1>
            <p>{move || ctx.t("welcome_help")}</p>
            <button class="main" on:click=move |_| ctx.open_settings(true)>{icon("add")}<span>{move || ctx.t("account_add")}</span></button>
            <h2>{move || ctx.t("welcome_keys")}</h2>
            <Profiles/>
        </section>
    }
}
