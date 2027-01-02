//! The window of Mince Email: the same mails, actions, shortcuts and frames as
//! the terminal interface.

mod actions;
mod acts;
mod api;
mod attachments;
mod chime;
mod compose;
mod contacts;
mod drag;
mod editor;
mod frames;
mod icons;
mod keys;
mod mails;
mod menu;
mod popup;
mod reader;
mod proposed;
mod recipients;
mod search;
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
    ctx.run(async move { ctx.load_setup().await?; ctx.refresh().await?; ctx.load_contacts().await });
    api::listen(move |told| match told {
        Told::Changed => ctx.run(ctx.refresh()),
        Told::Syncing(account, on) => {
            if on { ctx.failing.update(|f| { f.remove(&account); }); }
            ctx.syncing.update(|s| if on { s.insert(account); } else { s.remove(&account); });
            if !on { ctx.run(ctx.refresh()); }
        }
        Told::Failed(account, e) => {
            ctx.fail(&e);
            let reason = ctx.status.with_untracked(|s| s.text.clone());
            ctx.status.update(|s| s.text = format!("{account} · {reason}"));
            ctx.failing.update(|f| { f.insert(account, reason); });
        }
        Told::Contacts => ctx.run(ctx.load_contacts()),
        Told::Importing(done, all) => if ctx.cards.importing.get_untracked() { ctx.say(ctx.with_values("import_progress", &[("done", &done.to_string()), ("all", &all.to_string())])); },
        Told::Closing => ctx.run(ctx.quit()),
    });
    keys::listen(ctx);
    drag::listen(ctx);
    // Back from a text editor: the files of the configuration may have changed
    window_event_listener(leptos::ev::focus, move |_| ctx.run(ctx.reload_files()));
    // What is written is saved from time to time
    set_interval(move || ctx.run(async move { if !ctx.editing_file() { ctx.save_draft().await?; } Ok(()) }), std::time::Duration::from_secs(10));
    // Screen readers and hyphens follow the language in use
    Effect::new(move |_| if let Some(e) = document().document_element() { let _ = e.set_attribute("lang", &ctx.language()); });
    let theme = move || ctx.setup.with(|s| format!("<style>{}</style>", s.theme.replace("</", "")));
    let place = Memo::new(move |_| (ctx.in_settings(), ctx.in_contacts()));
    let size = move || format!("font-size: {}px", ctx.setup.with(|s| s.settings.font_size));
    view! {
        <div hidden inner_html=theme></div>
        <div class="app" style=size>
            <tabs::TabBar/>
            {move || match place.get() {
                (true, _) => view! { <settings::Settings/> }.into_any(),
                (_, true) => view! { <contacts::ContactsView/> }.into_any(),
                _ => view! { <frames::Columns/> }.into_any(),
            }}
            <footer class="status toast" role=move || if ctx.status.with(|s| s.error) { "alert" } else { "status" } class:error=move || ctx.status.with(|s| s.error) class:done=move || ctx.status.with(|s| s.done)>
                // Drawn again each time: it fades from then
                {move || ctx.status.with(|s| (!s.text.is_empty() || s.leaves).then(|| view! { <p style=s.undo.map(|n| format!("animation-delay: {n}s"))>{s.done.then(|| icons::icon("check"))}{if s.leaves { view! { <Leaving seconds=s.undo.unwrap_or_default()/> }.into_any() } else { s.text.clone().into_any() }}{s.undo.map(|_| view! { <button title=ctx.shortcut("undo_mail") on:click=move |_| ctx.undo()>{ctx.t("undo")}</button> })}</p> }))}
            </footer>
            <drag::Held/>
            <popup::Popups/>
        </div>
    }
}

/// The seconds before a mail leaves, counted down.
#[component]
fn Leaving(seconds: u32) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let left = RwSignal::new(seconds);
    let tick = set_interval_with_handle(move || left.update(|n| *n = n.saturating_sub(1)), std::time::Duration::from_secs(1)).ok();
    on_cleanup(move || if let Some(t) = tick { t.clear(); });
    // Read aloud once, not every second
    view! { <span class="leaving" aria-live="off">{move || match left.get() { 0 => ctx.t("sending"), n => ctx.with_values("sending_soon", &[("count", &n.to_string())]) }}</span> }
}

/// `text` as HTML, for the pieces drawn by hand.
fn piece(class: &str, text: &str) -> String { format!("<span class=\"{}\">{}</span>", escape(class), escape(text)) }
