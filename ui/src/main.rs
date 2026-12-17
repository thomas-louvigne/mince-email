//! The window of Mince Email: the same mails, actions, shortcuts and frames as
//! the terminal interface.

mod actions;
mod api;
mod compose;
mod editor;
mod frames;
mod icons;
mod keys;
mod mails;
mod popup;
mod reader;
mod settings;
mod state;
mod tabs;
mod welcome;

use leptos::prelude::*;
use mince_core::html::escape;
use mince_core::wire::Told;
use state::Ctx;

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    let ctx = Ctx::new();
    provide_context(ctx);
    ctx.run(async move { ctx.load_setup().await?; ctx.refresh().await });
    api::listen(move |told| match told {
        Told::Changed => ctx.run(ctx.refresh()),
        Told::Syncing(account, on) => {
            ctx.syncing.update(|s| if on { s.insert(account); } else { s.remove(&account); });
            if !on { ctx.run(ctx.refresh()); }
        }
        Told::Failed(account, e) => { ctx.fail(&e); ctx.status.update(|s| s.text = format!("{account} · {}", s.text)); }
        Told::Closing => ctx.run(ctx.quit()),
    });
    keys::listen(ctx);
    // Back from a text editor: the files of the configuration may have changed
    window_event_listener(leptos::ev::focus, move |_| ctx.run(ctx.reload_files()));
    // What is written is saved from time to time
    set_interval(move || ctx.run(async move { ctx.save_draft().await.map(|_| ()) }), std::time::Duration::from_secs(10));
    let theme = move || ctx.setup.with(|s| format!("<style>{}</style>", s.theme.replace("</", "")));
    let settings = Memo::new(move |_| ctx.in_settings());
    let size = move || format!("font-size: {}px", ctx.setup.with(|s| s.settings.font_size));
    view! {
        <div hidden inner_html=theme></div>
        <div class="app" style=size>
            <tabs::TabBar/>
            <Show when=move || settings.get() fallback=|| view! { <frames::Columns/> }><settings::Settings/></Show>
            <footer class="status toast" role="status" class:error=move || ctx.status.with(|s| s.error) class:done=move || ctx.status.with(|s| s.done)>
                // Drawn again each time: it fades from then
                {move || ctx.status.with(|s| (!s.text.is_empty()).then(|| view! { <p>{s.done.then(|| icons::icon("check"))}{s.text.clone()}</p> }))}
            </footer>
            <popup::Popups/>
        </div>
    }
}

/// `text` as HTML, for the pieces drawn by hand.
fn piece(class: &str, text: &str) -> String { format!("<span class=\"{}\">{}</span>", escape(class), escape(text)) }
