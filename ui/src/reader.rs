//! The mail read. Its HTML comes cleaned of all that runs, and is drawn apart
//! from the window, whose styles and places it can't reach.

use crate::api::ask;
use crate::icons::{icon, ring};
use crate::popup::Popup;
use crate::state::{Ctx, Focus};
use leptos::prelude::*;
use mince_core::compose::Draft;
use mince_core::html::linkify;
use mince_core::keybindings::MailAction;
use mince_core::list::in_junk;
use mince_core::mail::{join_addresses, site, Mail};
use mince_core::site::is_feigned;
use mince_core::wire::Action;
use serde_json::json;
use wasm_bindgen::JsCast;

/// What a mail is drawn with: on white, as its author saw it; a text in the colours of the theme.
const STYLE: &str = "<style>
:host { display: block; }
.html { background: #fff; color: #111; padding: 1.4em 1.6em; font-family: sans-serif; overflow-x: auto; border-radius: 10px; }
.html img { max-width: 100%; height: auto; }
.text { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.6; }
.text a { color: var(--link); }
blockquote { margin: 0 0 0 .6em; padding-left: .8em; border-left: 2px solid #999; }
</style>";

fn drawn(m: &Mail) -> String {
    match &m.html {
        Some(html) => format!("{STYLE}<div class=\"html\">{html}</div>"),
        None => format!("{STYLE}<div class=\"text\">{}</div>", linkify(&m.text)),
    }
}

/// The mail scrolled by so many heights of its view.
pub fn scroll(heights: f64) {
    if let Ok(Some(e)) = document().query_selector(".reader") {
        e.set_scroll_top((f64::from(e.scroll_top()) + heights * f64::from(e.client_height())).clamp(0.0, 1e7) as i32);
    }
}

/// The date in full, as the language in use writes it.
pub fn long_date(date: i64, language: &str) -> String {
    let d = js_sys::Date::new(&(date as f64 * 1000.0).into());
    let how = js_sys::Object::new();
    for (k, v) in [("dateStyle", "full"), ("timeStyle", "short")] { let _ = js_sys::Reflect::set(&how, &k.into(), &v.into()); }
    d.to_locale_string(language, &how).into()
}

/// The link of the mail an event is on, and where it leads.
fn link_of(ev: &web_sys::Event) -> Option<(web_sys::Element, String)> {
    // The target seen from outside of the mail is the mail itself
    let link = ev.composed_path().iter().find_map(|e| e.dyn_into::<web_sys::Element>().ok()?.closest("a[href]").ok()?)?;
    let url = link.get_attribute("href")?;
    Some((link, url))
}

/// A link followed: in the browser, or a mail written. One that shows the address of
/// another site is only put in `feigned`: the user is asked first.
fn follow(ctx: Ctx, ev: &web_sys::Event, flash: RwSignal<bool>, feigned: RwSignal<Option<String>>) {
    let Some((link, url)) = link_of(ev) else { return };
    ev.prevent_default();
    if let Some(to) = url.strip_prefix("mailto:") {
        let to = js_sys::decode_uri_component(to.split('?').next().unwrap_or_default()).map(String::from).unwrap_or_default();
        let account = ctx.account();
        ctx.run(async move {
            let draft: Draft = ask("new_draft", json!({ "account": account })).await?;
            ctx.compose(Draft { to, ..draft }, None).await
        });
    } else if is_feigned(&link.text_content().unwrap_or_default(), &url) {
        feigned.set(Some(url));
    } else {
        open(ctx, url, flash);
    }
}

/// `url` opened in the browser. It is told, when the settings want it: heard at once, then
/// seen in `flash` and the status.
fn open(ctx: Ctx, url: String, flash: RwSignal<bool>) {
    let told = ctx.setup.with_untracked(|s| s.settings.link_feedback);
    if told { crate::chime::play(); }
    ctx.run(async move {
        ask::<()>("open_link", json!({ "url": url })).await?;
        if told {
            ctx.succeed(ctx.with_values("link_opened", &[("site", site(&url))]));
            flash.set(true);
            set_timeout(move || { flash.try_set(false); }, std::time::Duration::from_millis(900));
        }
        Ok(())
    });
}

#[component]
pub fn Reader() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let host = NodeRef::<leptos::html::Div>::new();
    // A link of the mail just opened
    let flash = RwSignal::new(false);
    // Where a link leads that shows another address
    let feigned = RwSignal::new(None::<String>);
    let view = NodeRef::<leptos::html::Section>::new();
    let html = Memo::new(move |_| ctx.opened.with(|o| o.as_ref().map(|o| (o.mail.envelope.id.clone(), drawn(&o.mail)))));
    Effect::new(move |_| {
        let (Some(host), Some((_, html))) = (host.get(), html.get()) else { return };
        let root = host.shadow_root().or_else(|| host.attach_shadow(&web_sys::ShadowRootInit::new(web_sys::ShadowRootMode::Open)).ok());
        if let Some(root) = root { root.set_inner_html(&html); }
        feigned.set(None);
        if let Some(v) = view.get() { v.set_scroll_top(0); if ctx.focus.get_untracked() == Focus::Reader { let _ = v.focus(); } }
    });
    let name = move |a: MailAction| ctx.t(&format!("action_{}", a.id()));
    let act = move |a: MailAction| {
        ctx.focus.set(Focus::Reader);
        ctx.only_read.set_value(true);
        crate::actions::mail(ctx, a);
        ctx.only_read.set_value(false);
    };
    let button = move |a: MailAction, class: &'static str| view! { <button class=class aria-label=move || name(a) title=move || format!("{} ({})", name(a), ctx.shortcut(a.id())) on:click=move |_| act(a)>{icon(a.id())}<span>{move || name(a)}</span></button> };
    let flags = Memo::new(move |_| ctx.opened.with(|o| o.as_ref().map(|o| o.mail.envelope.flags).unwrap_or_default()));
    let tool = move |a: MailAction| view! { <button class="tool" class:on=move || a == MailAction::ToggleStar && flags.get().starred aria-label=move || name(a) title=move || format!("{} ({})", name(a), ctx.shortcut(a.id())) on:click=move |_| act(a)>{icon(a.id())}</button> };
    let mail = move |read: fn(&Mail) -> String| ctx.opened.with(|o| o.as_ref().map(|o| read(&o.mail)).unwrap_or_default());
    let tags = move || ctx.opened.with(|o| o.as_ref().map(|o| (o.mail.envelope.id.clone(), o.mail.envelope.tags.clone()))).map(|(id, tags)| tags.into_iter().map(|t| {
        let color = ctx.tag_color(&t);
        let (id, label, name) = (id.clone(), ctx.with_values("tag_remove", &[("name", &t)]), t.clone());
        view! { <span class="tag" style=color>{t}<button class="tool" aria-label=label.clone() title=label on:click=move |_| ctx.act(vec![id.clone()], Action::Tag(name.clone(), false))>{icon("close")}</button></span> }
    }).collect_view());
    let people = move |key: &'static str, read: fn(&Mail) -> String| view! {
        <Show when=move || !mail(read).is_empty()><div class="people"><span>{move || ctx.t(key)}</span>{move || mail(read)}</div></Show>
    };
    view! {
        <section class="reader" class:link-followed=move || flash.get() tabindex="-1" node_ref=view aria-label=move || mail(|m| m.envelope.subject.clone()) on:focusin=move |_| ctx.focus.set(Focus::Reader)>
            <div class="toolbar">
                <Show when=move || ctx.tabs.with(|t| t.at() > 0) || ctx.setup.with(|s| !s.settings.beside)>
                    <button class="quiet back" aria-label=move || ctx.t("back_to_list") title=move || ctx.t("back_to_list") on:click=move |_| crate::actions::to_list(ctx)>{icon("left")}<span>{move || ctx.t("back_to_list")}</span></button>
                </Show>
                {button(MailAction::Reply, "main")}{button(MailAction::ReplyAll, "quiet")}{button(MailAction::Forward, "quiet")}
                <span class="end"></span>
                {[MailAction::Archive, MailAction::Move, MailAction::Tag, MailAction::ToggleStar, MailAction::ToggleRead, MailAction::Delete].map(tool).collect_view()}
                <button class="tool" aria-label=move || ctx.t("more") title=move || format!("{} ({})", ctx.t("more"), ctx.shortcut("command_list")) on:click=move |_| { ctx.focus.set(Focus::Reader); ctx.popup.set(Some(Popup::Commands)); }>{icon("more")}</button>
            </div>
            <h1>{move || mail(|m| m.envelope.subject.clone())}</h1>
            <div class="tags">{tags}</div>
            <div class="sender">
                {move || ring(ctx, mail(|m| m.envelope.id.account.clone()))}
                <div>
                    <strong>{move || mail(|m| m.envelope.from.shown().into())}</strong>
                    <span class="address">{move || mail(|m| if m.envelope.from.name.is_empty() { String::new() } else { m.envelope.from.email.clone() })}</span>
                    {people("field_to", |m| join_addresses(&m.envelope.to))}
                    {people("field_cc", |m| join_addresses(&m.envelope.cc))}
                </div>
                <time>{move || { let date = ctx.opened.with(|o| o.as_ref().map(|o| o.mail.envelope.date)).unwrap_or_default(); long_date(date, &ctx.language()) }}</time>
            </div>
            <Show when=move || ctx.opened.with(|o| o.as_ref().is_some_and(|o| ctx.folders.with(|f| in_junk(f, std::slice::from_ref(&o.mail.envelope)))))>
                <div class="notice"><span>{move || ctx.t("in_spam")}</span>{button(MailAction::NotSpam, "")}</div>
            </Show>
            <Show when=move || ctx.opened.with(|o| o.as_ref().is_some_and(|o| o.mail.doubtful))>
                <div class="notice warning" role="alert"><span>{move || ctx.t("sender_doubtful")}</span></div>
            </Show>
            {move || feigned.get().map(|url| { let said = ctx.with_values("link_feigned", &[("site", site(&url))]); view! {
                <div class="notice warning feigned" role="alert"><span>{said}</span><button on:click=move |_| { feigned.set(None); open(ctx, url.clone(), flash); }>{ctx.t("link_open_anyway")}</button></div>
            } })}
            <Show when=move || ctx.opened.with(|o| o.as_ref().is_some_and(|o| o.mail.blocked_images))>
                <div class="notice"><span>{move || ctx.t("images_blocked")}</span>{[MailAction::LoadImages, MailAction::AlwaysLoadImages].map(|a| view! { <button title=move || ctx.shortcut(a.id()) on:click=move |_| act(a)>{move || name(a)}</button> }).collect_view()}</div>
            </Show>
            <div class="mail" node_ref=host on:click=move |ev| follow(ctx, &ev, flash, feigned) on:auxclick=move |ev| follow(ctx, &ev, flash, feigned)
                on:mouseover=move |ev| if let Some((link, url)) = link_of(&ev) { let _ = link.set_attribute("title", &url); }></div>
        </section>
    }
}
