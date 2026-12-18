//! The list of the mails: only the lines in view are drawn, however long it is.
//! The accounts run down its side as the lines of a metro map, each mail a station.

use crate::acts::Selection;
use crate::compose::focus_soon;
use crate::icons::{color, icon, ring};
use crate::state::{Ctx, Focus};
use crate::{actions, frames};
use leptos::prelude::*;
use mince_core::account::mailboxes;
use mince_core::keybindings::MailAction;
use mince_core::list::{is_junk, Row};
use mince_core::mail::{Envelope, Folder, FolderKind, MailId};
use mince_core::wire::Source;

/// The heights of a line, in pixels: beside the mail, and over the whole width.
const HEIGHTS: [f64; 2] = [78.0, 42.0];

struct Line { row: usize, who: String, date: String, subject: String, extract: String, class: String, count: usize, open: Option<bool>, marks: Vec<&'static str>, account: String, id: MailId, tags: Vec<String> }

fn line(ctx: Ctx, row: usize, r: &Row, e: &Envelope) -> Line {
    let mut class = String::from("line");
    for (on, name) in [(r.unread, " unread"), (r.count == 0, " inside"), (r.count > 1, " many")] { if on { class.push_str(name); } }
    let marks = [(r.starred, "starred"), (e.flags.answered, "answered"), (e.has_attachments, "attach")].into_iter().filter(|(on, _)| *on).map(|(_, m)| m).collect();
    let open = (r.count > 1).then(|| ctx.rows.with(|rows| rows.get(row + 1).is_some_and(|next| next.count == 0)));
    Line { row, who: e.from.shown().into(), date: frames::short_date(e.date, &ctx.language()), subject: e.subject.clone(), extract: e.extract.clone(), class, count: r.count, open, marks, account: e.id.account.clone(), id: e.id.clone(), tags: e.tags.clone() }
}

/// The tag whose folder is shown: no need to repeat it on each mail.
fn tag_shown(ctx: Ctx) -> Option<String> {
    let Source::Folder { account, name } = ctx.source.get() else { return None };
    ctx.folders.with(|f| f.iter().find(|f| f.account == account && f.name == name).and_then(Folder::tag).map(String::from))
}

/// Where the line of each account goes, in pixels from the edge of the list.
fn tracks(ctx: Ctx) -> Vec<(String, f64)> {
    let accounts: Vec<String> = match ctx.source.get() {
        Source::Folder { account, .. } => vec![account],
        s if s.is_shared() => ctx.setup.with(|s| mailboxes(&s.accounts).map(|a| a.name.clone()).collect()),
        _ => vec![],
    };
    let gap = (54.0 / accounts.len() as f64).min(18.0);
    accounts.into_iter().enumerate().map(|(i, a)| (a, 22.0 + i as f64 * gap)).collect()
}

#[component]
pub fn Mails() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Div>::new();
    let (top, set_top) = signal(0.0);
    let (height, set_height) = signal(900.0);
    let wide = Memo::new(move |_| ctx.setup.with(|s| !s.settings.beside));
    let tall = move || HEIGHTS[usize::from(wide.get())];
    let tracks = Memo::new(move |_| tracks(ctx));
    let total = move || if ctx.source.with(|s| *s == Source::Drafts) { ctx.drafts.with(Vec::len) } else { ctx.rows.with(Vec::len) };
    let measure = move || if let Some(n) = node.get_untracked() { set_top.set(f64::from(n.scroll_top())); set_height.set(f64::from(n.client_height())); };
    let resized = window_event_listener(leptos::ev::resize, move |_| measure());
    on_cleanup(move || resized.remove());
    // The line of the cursor in view
    Effect::new(move |_| {
        let (at, Some(n)) = (ctx.row_at.get() as f64 * tall(), node.get()) else { return };
        let (from, view) = (f64::from(n.scroll_top()), f64::from(n.client_height()));
        if at < from { n.set_scroll_top(at as i32); } else if at + tall() > from + view && view > 0.0 { n.set_scroll_top((at + tall() - view) as i32); }
        measure();
    });
    let first = Memo::new(move |_| ((top.get() / tall()) as usize).saturating_sub(5));
    let shown = Memo::new(move |_| (height.get() / tall()) as usize + 12);
    let lines = move || {
        let (first, shown) = (first.get(), shown.get());
        let lines: Vec<Line> = if ctx.source.with(|s| *s == Source::Drafts) {
            ctx.drafts.with(|d| d.iter().enumerate().skip(first).take(shown).map(|(row, d)| Line {
                row, who: d.draft.to.clone(), date: String::new(), subject: d.draft.subject.clone(), extract: mince_core::mail::extract(&d.draft.body), class: "line".into(), count: 1, open: None, marks: vec![], account: String::new(), id: MailId::default(), tags: vec![],
            }).collect())
        } else {
            ctx.mails.with(|m| ctx.rows.with(|r| r.iter().enumerate().skip(first).take(shown).filter_map(|(i, r)| Some(line(ctx, i, r, m.get(r.mail)?))).collect()))
        };
        let here = tag_shown(ctx);
        lines.into_iter().map(|l| {
            let row = l.row;
            let unfold = |class: &'static str, shown: AnyView| l.open.map(|open| view! {
                <button class=class tabindex="-1" aria-expanded=open.to_string() aria-label=ctx.t("action_toggle_thread") title=format!("{} ({})", ctx.t("action_toggle_thread"), ctx.shortcut("toggle_thread")) on:click=move |ev| { ev.stop_propagation(); actions::toggle_thread(ctx, row); }>{shown}</button>
            });
            let (triangle, count) = (unfold("fold", icon("fold").into_any()), unfold("count", l.count.into_any()));
            let station = tracks.with(|t| t.iter().find(|(a, _)| *a == l.account).map(|(a, x)| format!("left: {x}px; {}", color(ctx, a)))).map(|style| view! {
                // The station is also what selects its mail
                <button class="pick" tabindex="-1" aria-label=ctx.t("action_select_mail") title=format!("{} ({})", ctx.t("action_select_mail"), ctx.shortcut("select_mail")) on:click=move |ev| { ev.stop_propagation(); ctx.pick(row, ev.shift_key()); focus_soon(".mails"); }></button>
                <i class="station" style=style>{icon("check")}</i>
            });
            let tags = l.tags.into_iter().filter(|t| Some(t) != here.as_ref()).map(|t| { let color = ctx.tag_color(&t); view! { <em class="tag" style=color>{t}</em> } }).collect_view();
            let (id, again) = (l.id.clone(), l.id);
            view! {
                <div class=l.class id=format!("mail-{row}") role="option" class:picked=move || ctx.picked.with(|p| p.contains(&id)) aria-checked=move || ctx.picked.with(|p| p.contains(&again)).to_string() aria-selected=move || (ctx.row_at.get() == row).to_string() style=move || format!("top: {}px; height: {}px", row as f64 * tall(), tall())
                    on:pointerdown=move |ev| ctx.grab(row, &ev)
                    on:contextmenu=move |ev| ctx.mail_menu(&ev, row)
                    on:click=move |ev| { if ctx.drag.moving.get_untracked() { /* The end of a drag */ } else if ev.shift_key() { ctx.pick(row, true); } else { ctx.row_at.set(row); if ev.ctrl_key() || ev.meta_key() { actions::open_row_in_tab(ctx); } else { actions::open(ctx); } } }>
                    {station}
                    <span class="who">{triangle}<b>{l.who}</b>{count}</span>
                    <span class="what"><strong>{l.subject}</strong><span>{l.extract}</span></span>
                    <span class="marks">{l.marks.into_iter().map(icon).collect_view()}</span><span class="labels">{tags}</span><span class="date">{l.date}</span>
                </div>
            }
        }).collect_view()
    };
    let map = move || tracks.get().into_iter().map(|(a, x)| view! { <i class="track" style=format!("left: {x}px; {}", color(ctx, &a))></i> }).collect_view();
    let edge = move || tracks.with(|t| t.last().map_or(20.0, |(_, x)| x + 22.0));
    view! {
        <Show when=move || ctx.picked.with(|p| p.is_empty()) fallback=Selection><Accounts/><AllSpam/></Show>
        <div class="mails" class:wide=wide role="listbox" aria-multiselectable="true" tabindex="0" node_ref=node data-focus="mails" style=move || format!("--edge: {}px", edge()) aria-label=move || ctx.t("frame_mails") aria-activedescendant=move || format!("mail-{}", ctx.row_at.get())
            on:scroll=move |_| measure() on:focus=move |_| ctx.focus.set(Focus::Mails)>
            <div class="map" style=move || format!("height: {}px", total() as f64 * tall())>{map}{lines}</div>
            <Show when=move || total() == 0 && !ctx.setup.with(|s| s.accounts.is_empty())><p class="empty">{move || ctx.t("no_mail")}</p></Show>
        </div>
    }
}

/// In the spam folder, the button that empties it.
#[component]
fn AllSpam() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let here = Memo::new(move |_| ctx.mails.with(|m| !m.is_empty()) && ctx.folders.with(|f| ctx.source.with(|s| is_junk(f, s))));
    view! {
        <Show when=move || here.get()>
            <div class="pills at-end"><button title=move || ctx.shortcut("delete_all_spam") on:click=move |_| actions::mail(ctx, MailAction::DeleteAllSpam)>{icon("delete_mail")}<span>{move || ctx.t("action_delete_all_spam")}</span></button></div>
        </Show>
    }
}

/// The inboxes, together or one account at a time.
#[component]
fn Accounts() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let inboxes = move || {
        let accounts = ctx.setup.with(|s| s.accounts.iter().map(|a| a.name.clone()).collect::<Vec<_>>());
        ctx.folders.with(|f| accounts.iter().filter_map(|a| f.iter().find(|f| f.account == *a && f.kind == FolderKind::Inbox)).map(|f| (f.account.clone(), f.name.clone())).collect::<Vec<_>>())
    };
    let choice = move |source: Source, what: AnyView, label: String| {
        let chosen = ctx.source.with(|s| *s == source).to_string();
        view! { <button aria-pressed=chosen title=label on:click=move |_| ctx.show(source.clone())>{what}</button> }
    };
    move || {
        let inboxes = inboxes();
        let here = match ctx.source.get() { Source::Inboxes => true, Source::Folder { account, name } => inboxes.contains(&(account, name)), _ => false };
        (here && inboxes.len() > 1).then(|| view! {
            <div class="pills" role="group" aria-label=ctx.t("settings_accounts")>
                {choice(Source::Inboxes, ctx.t("all_accounts").into_any(), ctx.t("all_inboxes"))}
                {inboxes.into_iter().map(|(account, name)| {
                    let label = ctx.with_values("one_account", &[("name", &account)]);
                    choice(Source::Folder { account: account.clone(), name }, view! { {ring(ctx, account.clone())}<span>{account}</span> }.into_any(), label)
                }).collect_view()}
            </div>
        })
    }
}
