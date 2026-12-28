//! The columns of frames, which the user moves, and the mail between them.

use crate::attachments::Attachments;
use crate::compose::{focus_soon, Compose};
use crate::mails::Mails;
use crate::reader::Reader;
use crate::popup::{AskFor, Popup};
use crate::state::{Ctx, Focus};
use crate::welcome::Welcome;
use crate::{actions, icons, keys};
use leptos::prelude::*;
use mince_core::account::mailboxes;
use mince_core::folders::{nested, title};
use mince_core::keybindings::{display, AppAction};
use mince_core::layout::Column;
use mince_core::line::titled;
use mince_core::mail::{Folder, FolderKind};
use mince_core::wire::Source;
use mince_core::Frame;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

impl Ctx {
    /// The shortcut of an action, as it is read.
    pub fn shortcut(&self, id: &str) -> String { self.setup.with(|s| s.keybindings.of(id).iter().map(|k| display(k)).collect::<Vec<_>>().join(", ")) }

    /// Whether the list shows what a search found, in front.
    pub fn searching(&self) -> bool { self.source.with(|s| matches!(s, Source::Search(_))) && self.tabs.with(|t| t.at()) == 0 }

    /// The language in use, as browsers name it.
    pub fn language(&self) -> String { self.t("language_code") }
}

/// In a list: the time today, else the day.
pub fn short_date(date: i64, language: &str) -> String {
    let d = js_sys::Date::new(&(date as f64 * 1000.0).into());
    let now = js_sys::Date::new_0();
    let same_year = d.get_full_year() == now.get_full_year();
    let today = same_year && d.get_month() == now.get_month() && d.get_date() == now.get_date();
    let how = js_sys::Object::new();
    let parts: &[(&str, &str)] = if today { &[("hour", "2-digit"), ("minute", "2-digit")] } else if same_year { &[("day", "numeric"), ("month", "short")] } else { &[("dateStyle", "short")] };
    for (k, v) in parts { let _ = js_sys::Reflect::set(&how, &(*k).into(), &(*v).into()); }
    d.to_locale_string(language, &how).into()
}

fn all(css: &str) -> Vec<HtmlElement> {
    let Ok(found) = document().query_selector_all(css) else { return vec![] };
    (0..found.length()).filter_map(|i| found.item(i)?.dyn_into().ok()).collect()
}

/// The keyboard to the next button of its frame, or `n` further.
pub fn step(n: isize) {
    let Some(here) = keys::active::<HtmlElement>("[data-focus] button") else { return };
    let Some(frame) = here.closest("[data-focus]").ok().flatten().and_then(|f| f.get_attribute("data-focus")) else { return };
    let buttons = all(&format!("[data-focus={frame}] button"));
    let at = buttons.iter().position(|b| *b == here).unwrap_or(0) as isize;
    let to = at.saturating_add(n).clamp(0, buttons.len() as isize - 1) as usize;
    let _ = buttons[to].focus();
}

/// The parts that can have the keyboard, in their order on the screen, with what takes it.
pub fn regions() -> Vec<(Focus, HtmlElement)> {
    all("[data-focus], .reader, .compose input").into_iter().fold(vec![], |mut parts: Vec<(Focus, HtmlElement)>, e| {
        let focus = match e.get_attribute("data-focus").as_deref() {
            Some("folders") => Focus::Folders, Some("mails") => Focus::Mails, Some("thread") => Focus::Thread, Some("attachments") => Focus::Attachments,
            _ if e.class_list().contains("reader") => Focus::Reader, _ => Focus::Compose,
        };
        let target = if matches!(focus, Focus::Folders | Focus::Thread | Focus::Attachments) {
            e.query_selector("[aria-current=true]").ok().flatten().or_else(|| e.query_selector("button").ok().flatten()).and_then(|b| b.dyn_into().ok())
        } else { Some(e) };
        if let Some(t) = target && !parts.iter().any(|(f, _)| *f == focus) { parts.push((focus, t)); }
        parts
    })
}

#[component]
pub fn Columns() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let empty = move |f: Frame| match f {
        Frame::Thread => ctx.opened.with(|o| o.as_ref().is_none_or(|o| o.thread.len() < 2)),
        Frame::Attachments => ctx.opened.with(|o| o.as_ref().is_none_or(|o| o.mail.attachments.is_empty())),
        _ => false,
    };
    // A tab of its own shows a mail and what goes with it
    let aside = Memo::new(move |_| ctx.tabs.with(|t| t.at()) > 0);
    // In two columns, the list and the mail take turns at the same place
    let turns = Memo::new(move |_| aside.get() || ctx.setup.with(|s| !s.settings.beside && !s.settings.layout.hidden.contains(&Frame::Mails)));
    let writing = Memo::new(move |_| ctx.writing_here());
    let busy = Memo::new(move |_| aside.get() || writing.get() || ctx.opened.with(Option::is_some) || ctx.setup.with(|s| s.accounts.is_empty()));
    let nothing = move || if ctx.setup.with(|s| s.accounts.is_empty()) { view! { <Welcome/> }.into_any() } else { view! { <p class="empty">{move || ctx.t("no_mail_open")}</p> }.into_any() };
    let column = move |c: Column| {
        // Drawn again only when its frames change
        let shown = Memo::new(move |_| ctx.setup.with(|s| s.settings.layout.shown(c)).into_iter().filter(|f| !empty(*f) && (!aside.get() || matches!(f, Frame::Thread | Frame::Attachments)) && !(*f == Frame::Mails && turns.get() && busy.get())).collect::<Vec<_>>());
        let wide = Memo::new(move |_| turns.get() && !busy.get() && shown.with(|s| s.contains(&Frame::Mails)));
        let i = Column::ALL.iter().position(|o| *o == c).unwrap_or(0);
        let width = move || if wide.get() { "flex: 1".to_string() } else { format!("flex-basis: {}%", ctx.setup.with(|s| s.settings.widths[i])) };
        view! {
            <Show when=move || shown.with(|s| !s.is_empty())>
                <div class="column" class:last=i == 2 class:list=move || shown.with(|s| s.contains(&Frame::Mails)) style=width>
                    {move || shown.get().into_iter().map(|f| view! { <FrameView frame=f/> }).collect_view()}
                    <Show when=move || !wide.get()><Grip column=i/></Show>
                </div>
            </Show>
        }
    };
    view! {
        <main class="columns" class:dragging=ctx.drag.moving>
            {column(Column::Left)}
            {column(Column::Middle)}
            <Show when=move || !turns.get() || busy.get()>
                <div class="center">
                    <Show when=move || writing.get() fallback=move || view! {
                        <Show when=move || ctx.opened.with(Option::is_some) fallback=nothing><Reader/></Show>
                    }><Compose/></Show>
                </div>
            </Show>
            {column(Column::Right)}
        </main>
    }
}

/// The edge of a column, moved to make it wider.
#[component]
fn Grip(column: usize) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (held, set_held) = signal(false);
    let resize = move |x: f64| ctx.setup.update(|s| {
        let percent = x / window().inner_width().ok().and_then(|w| w.as_f64()).unwrap_or(1400.0) * 100.0;
        let before = if column == 1 && !s.settings.layout.shown(Column::Left).is_empty() { f64::from(s.settings.widths[0]) } else { 0.0 };
        s.settings.widths[column] = (if column == 2 { 100.0 - percent } else { percent - before }).clamp(10.0, 60.0) as u16;
    });
    view! {
        <div class="grip" role="separator" aria-orientation="vertical" tabindex="0" aria-label=move || ctx.t("column_width") aria-valuenow=move || ctx.setup.with(|s| s.settings.widths[column].to_string())
            on:keydown=move |ev| {
                let n = match ev.key().as_str() { "ArrowLeft" => -1, "ArrowRight" => 1, _ => return };
                ev.prevent_default();
                // The edge of the last column is on its left
                let n = if column == 2 { -n } else { n };
                ctx.setup.update(|s| { let w = &mut s.settings.widths[column]; *w = w.saturating_add_signed(n).clamp(10, 60); });
                ctx.run(ctx.set_settings(ctx.setup.with_untracked(|s| s.settings.clone())));
            }
            on:pointerdown=move |ev| { set_held.set(true); if let Some(e) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) { let _ = e.set_pointer_capture(ev.pointer_id()); } }
            on:pointermove=move |ev| if held.get_untracked() { resize(f64::from(ev.client_x())); }
            on:pointerup=move |_| if held.get_untracked() { set_held.set(false); ctx.run(ctx.set_settings(ctx.setup.with_untracked(|s| s.settings.clone()))); }></div>
    }
}

#[component]
fn FrameView(frame: Frame) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let title = move || match (frame, ctx.source.get()) {
        (Frame::Mails, Source::Search(q)) => ctx.with_values("search_results", &[("query", &q)]),
        (Frame::Mails, Source::Inboxes) => ctx.t("all_inboxes"),
        (Frame::Mails, Source::Starred) => ctx.t("starred"),
        (Frame::Mails, Source::Drafts) => ctx.t("drafts"),
        (Frame::Mails, Source::Folder { account, name }) => ctx.folders.with(|all| all.iter().find(|f| f.account == account && f.name == name).map(|f| ctx.setup.with(|s| titled(&title(all, f, &f.label, |k| ctx.t(k)), &account, &s.accounts)))).unwrap_or_default(),
        (Frame::Actions, _) => "Mince".into(),
        _ => ctx.t(frame.label()),
    };
    let tools = (frame == Frame::Mails).then(|| view! { <div class="tools">
        <Show when=move || ctx.searching()><button class="tool" aria-label=move || ctx.t("search_leave") title=move || format!("{} ({})", ctx.t("search_leave"), display("Escape")) on:click=move |_| { ctx.leave_search(); actions::to_mails(ctx); }>{icons::icon("close")}</button></Show>
        {[AppAction::Search, AppAction::ToggleBeside].map(|a| tool(ctx, a)).collect_view()}</div> });
    let content = match frame {
        Frame::Actions => view! { <Buttons/> }.into_any(),
        Frame::Folders => view! { <Folders/> }.into_any(),
        Frame::Mails => view! { <Mails/> }.into_any(),
        Frame::Thread => view! { <Thread/> }.into_any(),
        Frame::Attachments => view! { <Attachments/> }.into_any(),
        Frame::Shortcuts => view! { <Shortcuts/> }.into_any(),
    };
    // A frame is moved by its title, dropped on another
    let drop = move |ev: web_sys::DragEvent| {
        ev.prevent_default();
        let Some(moved) = DRAGGED.take().filter(|m| *m != frame) else { return };
        let mut s = ctx.setup.with_untracked(|s| s.settings.clone());
        s.layout.put_before(moved, frame);
        ctx.run(ctx.set_settings(s));
    };
    view! {
        <section class=format!("frame {}", frame.label()) class:grows=frame.grows() on:dragover=move |ev| if DRAGGED.get().is_some() { ev.prevent_default(); } on:drop=drop>
            <header><h2 draggable="true" on:dragstart=move |_| DRAGGED.set(Some(frame)) on:dragend=move |_| DRAGGED.set(None)>{title}</h2>{tools}</header>
            {content}
        </section>
    }
}

thread_local! { static DRAGGED: std::cell::Cell<Option<Frame>> = const { std::cell::Cell::new(None) }; }

/// A button that is only an icon, named by its title.
pub fn tool(ctx: Ctx, a: AppAction) -> impl IntoView {
    let name = move || ctx.t(&format!("action_{}", a.id()));
    view! { <button class="tool" disabled=move || actions::lacks_account(ctx, a) aria-label=name title=move || format!("{} ({})", name(), ctx.shortcut(a.id())) on:click=move |_| actions::app(ctx, a)>{icons::icon(a.id())}</button> }
}

#[component]
fn Buttons() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    view! {
        <div class="buttons">
            <button class="main" disabled=move || actions::lacks_account(ctx, AppAction::Compose) on:click=move |_| actions::app(ctx, AppAction::Compose)>{icons::icon("compose")}<span>{move || ctx.t("action_compose")}</span><kbd>{move || ctx.shortcut("compose")}</kbd></button>
            {[AppAction::Sync, AppAction::OpenContacts, AppAction::OpenSettings].map(|a| tool(ctx, a)).collect_view()}
        </div>
    }
}

#[component]
fn Folders() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let entry = move |icon: Option<&'static str>, label: String, unread: u32, depth: usize, color: Option<String>, source: Source| {
        let here = { let source = source.clone(); move || ctx.source.with(|s| *s == source) };
        // Mails are dropped on the folders
        let (account, name) = match &source { Source::Folder { account, name } => (Some(account.clone()), Some(name.clone())), _ => (None, None) };
        let folder = account.clone().zip(name.clone());
        let under = { let folder = folder.clone(); move || folder.as_ref().is_some_and(|(a, n)| ctx.is_under(a, n)) };
        let (menu, taken) = (folder.clone(), folder.clone());
        let refused = move || ctx.drag.moving.get() && folder.as_ref().is_none_or(|(a, n)| ctx.dropping(a, n).is_none());
        let tag = color.is_some().then_some("tag");
        view! {
            <button class="entry" style=(depth > 0).then(|| format!("--depth: {depth}")) data-account=account data-folder=name class:under=under class:refused=refused disabled=source == Source::Starred && ctx.setup.with(|s| s.accounts.is_empty()) class:unread={unread > 0} aria-current=move || here().to_string()
                on:contextmenu=move |ev| match &menu { Some((a, n)) => ctx.folder_menu(&ev, a, Some(n)), None => ev.prevent_default() }
                on:pointerdown=move |ev| if let Some((a, n)) = &taken { ctx.grab_tag(a, n, &ev); }
                on:click=move |_| {
                    // The end of a drag
                    if ctx.drag.moving.get_untracked() { return; }
                    if ctx.renaming.with_untracked(Option::is_some) { ctx.renaming.set(None); }
                    if !ctx.setup.with_untracked(|s| s.settings.beside) { ctx.opened.set(None); } ctx.show(source.clone()); actions::to_mails(ctx); }>
                {icon.map(icons::icon)}<span class=tag style=color>{label}</span>{(unread > 0).then(|| view! { <span class="badge">{unread}</span> })}
            </button>
        }
    };
    let several = move || ctx.setup.with(|s| mailboxes(&s.accounts).count() > 1);
    let unread = move || ctx.folders.with(|f| f.iter().filter(|f| f.kind == FolderKind::Inbox).map(|f| f.unread).sum());
    view! {
        <nav class="entries" aria-label=move || ctx.t("frame_folders") data-focus="folders" on:focusin=move |_| ctx.focus.set(Focus::Folders)>
            {move || several().then(|| entry(Some("inboxes"), ctx.t("all_inboxes"), unread(), 0, None, Source::Inboxes))}
            {move || entry(Some("starred"), ctx.t("starred"), 0, 0, None, Source::Starred)}
            {move || entry(Some("drafts"), ctx.t("drafts"), 0, 0, None, Source::Drafts)}
            {move || ctx.setup.with(|s| mailboxes(&s.accounts).cloned().collect::<Vec<_>>()).into_iter().map(|a| {
                let folders = ctx.folders.with(|f| f.iter().filter(|f| f.account == a.name).cloned().collect::<Vec<_>>());
                let (name, account) = (a.name.clone(), a.name.clone());
                let add = view! { <button class="tool" aria-label=ctx.t("action_new_folder") title=ctx.t("action_new_folder") on:click=move |_| ctx.popup.set(Some(Popup::Ask(AskFor::Folder(name.clone(), None), String::new())))>{icons::icon("new_folder")}</button> };
                // Its last synchronisation failed: why, and a press tries again
                let failed = { let name = a.name.clone(); move || ctx.failing.with(|f| f.get(&name).cloned()).map(|reason| { let said = ctx.with_values("sync_failed", &[("reason", &reason)]); view! { <button class="tool failed" aria-label=said.clone() title=said on:click=move |_| actions::app(ctx, AppAction::Sync)>{icons::icon("failed")}</button> } }) };
                let email = (a.email != a.name).then(|| view! { <small>{a.email}</small> });
                // A tag dropped there goes in no other
                let at = a.name.clone();
                let (under, refused) = ({ let a = a.name.clone(); move || ctx.is_under(&a, "") }, { let a = a.name.clone(); move || ctx.drag.moving.get() && ctx.dropping(&a, "").is_none() });
                view! { <div class="account"><h3 data-account=at data-folder="" class:under=under class:refused=refused on:contextmenu=move |ev| ctx.folder_menu(&ev, &account, None)>{icons::ring(ctx, a.name.clone())}<span>{a.name}</span><div class="tools">{failed}{add}</div>{email}</h3>
                    {nested(&folders).into_iter().map(|n| { let f = n.folder;
                        if let Some(typed) = ctx.renaming.with(|r| r.as_ref().filter(|(r, _)| r.account == f.account && r.name == f.name).map(|(_, typed)| typed.clone())) { return view! { <NameChanged folder=f typed depth=n.depth/> }.into_any(); }
                        let color = f.tag().and_then(|t| ctx.tag_color(t)); entry(None, title(&folders, &f, &n.name, |k| ctx.t(k)), f.unread, n.depth, color, Source::Folder { account: f.account, name: f.name }).into_any() }).collect_view()}</div> }
            }).collect_view()}
        </nav>
    }
}

/// The line of a folder while its name is changed: Enter keeps it, Escape leaves it as it was.
#[component]
fn NameChanged(folder: Folder, typed: String, depth: usize) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    focus_soon(".renaming");
    let key = move |ev: web_sys::KeyboardEvent| {
        if ev.is_composing() || !matches!(ev.key().as_str(), "Enter" | "Escape") { return; }
        ev.prevent_default();
        let typed = ctx.renaming.with_untracked(|r| r.as_ref().map(|(_, typed)| typed.clone()));
        ctx.renaming.set(None);
        ctx.refocus();
        if ev.key() == "Enter" && let Some(typed) = typed { ctx.rename_folder(folder.clone(), typed); }
    };
    // The keyboard gone elsewhere leaves it; to another folder, its click does: the lines are drawn again
    let left = move |ev: web_sys::FocusEvent| {
        let to = ev.related_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        if to.is_some_and(|e| e.closest(".entries").ok().flatten().is_none()) { ctx.renaming.set(None); }
    };
    // What is typed is kept without drawing the lines again; a synchronisation does
    view! { <input type="text" class="entry renaming" spellcheck="false" style=format!("--depth: {depth}") aria-label=ctx.t("folder_new_name") value=typed on:keydown=key on:blur=left
        on:focus=move |ev| { let e = event_target::<web_sys::HtmlInputElement>(&ev); let end = e.value().encode_utf16().count() as u32; let _ = e.set_selection_range(end, end); }
        on:input=move |ev| ctx.renaming.update_untracked(|r| if let Some((_, typed)) = r { *typed = event_target_value(&ev); })/> }
}

#[component]
fn Thread() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    view! {
        <nav class="entries stops" aria-label=move || ctx.t("frame_thread") data-focus="thread" style=move || ctx.opened.with(|o| o.as_ref().map(|o| icons::color(ctx, &o.mail.envelope.id.account)).unwrap_or_default()) on:focusin=move |_| ctx.focus.set(Focus::Thread)>
            {move || ctx.opened.with(|o| o.as_ref().map(|o| (o.mail.envelope.message_id.clone(), o.thread.clone()))).map(|(here, thread)| thread.into_iter().map(|e| {
                let id = e.id.clone();
                view! { <button class="entry" aria-current=(e.message_id == here).to_string() on:click=move |_| ctx.run(ctx.read(id.clone(), false))><i></i><span>{e.from.shown().to_string()}</span><span class="date">{short_date(e.date, &ctx.language())}</span></button> }
            }).collect_view())}
        </nav>
    }
}

/// The shortcuts of the usual actions.
#[component]
fn Shortcuts() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let ids = ["reply", "reply_all", "forward", "archive", "delete_mail", "search", "command_list", "show_shortcuts"];
    view! { <dl class="keys">{ids.map(|id| view! { <dt>{move || ctx.shortcut(id)}</dt><dd>{move || ctx.t(&format!("action_{id}"))}</dd> }).collect_view()}</dl> }
}
