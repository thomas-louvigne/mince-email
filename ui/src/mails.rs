//! The list of the mails: only the lines in view are drawn, however long it is.
//! The accounts run down its side as the lines of a metro map, each mail a station.

use crate::acts::Selection;
use crate::compose::focus_soon;
use crate::icons::{color, icon, ring};
use crate::state::{Ctx, Focus, Listing};
use crate::{actions, frames};
use leptos::prelude::*;
use mince_core::account::mailboxes;
use mince_core::keybindings::MailAction;
use mince_core::line::{needs_names, nothing, spoken, tags_shown};
use mince_core::list::{is_junk, Row};
use mince_core::mail::{Envelope, Folder, FolderKind, MailId};
use mince_core::wire::Source;

/// The heights of a line, for each pixel of the text size: beside the mail, and over the whole width.
const HEIGHTS: [f64; 2] = [5.2, 2.8];

/// How many tags a line names, the same.
const TAGS: [usize; 2] = [1, 3];

struct Line { row: usize, who: String, date: String, subject: String, extract: String, class: String, count: usize, open: Option<bool>, marks: Vec<&'static str>, account: String, id: MailId, tags: Vec<String>, spoken: String }

fn line(ctx: Ctx, row: usize, r: &Row, e: &Envelope) -> Line {
    let mut class = String::from("line");
    for (on, name) in [(r.unread, " unread"), (r.count == 0, " inside"), (r.count > 1, " many")] { if on { class.push_str(name); } }
    let marks = [(r.starred, "starred"), (e.flags.answered, "answered"), (e.has_attachments, "attach")].into_iter().filter(|(on, _)| *on).map(|(_, m)| m).collect();
    let open = (r.count > 1).then(|| ctx.rows.with(|rows| rows.get(row + 1).is_some_and(|next| next.count == 0)));
    let date = frames::short_date(e.date, &ctx.language());
    let shared = ctx.source.with(Source::is_shared);
    let spoken = ctx.setup.with(|s| spoken(&s.texts, r, e, shared.then_some(e.id.account.as_str()), &date));
    Line { spoken, row, who: e.from.shown().into(), date, subject: e.subject.clone(), extract: e.extract.clone(), class, count: r.count, open, marks, account: e.id.account.clone(), id: e.id.clone(), tags: e.tags.clone() }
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
    let gap = (54.0 / accounts.len() as f64).clamp(9.0, 18.0);
    accounts.into_iter().enumerate().map(|(i, a)| (a, 22.0 + i as f64 * gap)).collect()
}

#[component]
pub fn Mails() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Div>::new();
    let (top, set_top) = signal(0.0);
    let (height, set_height) = signal(900.0);
    let wide = Memo::new(move |_| ctx.setup.with(|s| !s.settings.beside));
    let tall = Memo::new(move |_| HEIGHTS[usize::from(wide.get())] * f64::from(ctx.setup.with(|s| s.settings.font_size)));
    let tall = move || tall.get();
    let tracks = Memo::new(move |_| tracks(ctx));
    let total = move || if ctx.source.with(|s| *s == Source::Drafts) { ctx.drafts.with(Vec::len) } else { ctx.rows.with(Vec::len) };
    let measure = move || if let Some(n) = node.get_untracked() { set_top.set(f64::from(n.scroll_top())); set_height.set(f64::from(n.client_height())); ctx.page.set_value(((f64::from(n.client_height()) / untrack(tall)) as usize).saturating_sub(1).max(1)); };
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
    // The line of the cursor is always drawn: a screen reader is told of it by its name
    let apart = Memo::new(move |_| Some(ctx.row_at.get()).filter(|at| !(first.get()..first.get() + shown.get()).contains(at)));
    let lines = move || {
        let (first, shown, apart) = (first.get(), shown.get(), apart.get());
        let drawn = |i: usize| (first..first + shown).contains(&i) || Some(i) == apart;
        let lines: Vec<Line> = if ctx.source.with(|s| *s == Source::Drafts) {
            ctx.drafts.with(|d| d.iter().enumerate().filter(|(i, _)| drawn(*i)).map(|(row, d)| Line {
                row, who: d.draft.to.clone(), date: String::new(), subject: d.draft.subject.clone(), extract: mince_core::mail::extract(&d.draft.body), class: "line".into(), count: 1, open: None, marks: vec![], account: String::new(), id: MailId::default(), tags: vec![], spoken: format!("{}, {}", d.draft.to, d.draft.subject),
            }).collect())
        } else {
            ctx.mails.with(|m| ctx.rows.with(|r| r.iter().enumerate().filter(|(i, _)| drawn(*i)).filter_map(|(i, r)| Some(line(ctx, i, r, m.get(r.mail)?))).collect()))
        };
        let here = tag_shown(ctx);
        let (room, count) = (TAGS[usize::from(wide.get())], total());
        // Past the colours there are, the account is named
        let named = ctx.source.with(Source::is_shared) && ctx.setup.with(|s| needs_names(&s.accounts));
        lines.into_iter().map(|l| {
            let row = l.row;
            let unfold = |class: &'static str, shown: AnyView| l.open.map(|open| view! {
                <button class=class tabindex="-1" aria-expanded=open.to_string() aria-label=ctx.t("action_toggle_thread") title=format!("{} ({})", ctx.t("action_toggle_thread"), ctx.shortcut("toggle_thread")) on:click=move |ev| { ev.stop_propagation(); actions::toggle_thread(ctx, row); }>{shown}</button>
            });
            let (triangle, number_of) = (unfold("fold", icon("fold").into_any()), unfold("count", l.count.into_any()));
            let station = tracks.with(|t| t.iter().find(|(a, _)| *a == l.account).map(|(a, x)| format!("left: {x}px; {}", color(ctx, a)))).map(|style| view! {
                // The station is also what selects its mail
                <button class="pick" tabindex="-1" aria-label=ctx.t("select_this") title=format!("{} · {} ({})", ctx.t("select_this"), l.account, ctx.shortcut("select_mail")) on:click=move |ev| { ev.stop_propagation(); ctx.pick(row, ev.shift_key()); focus_soon(".mails"); }></button>
                <i class="station" style=style>{icon("check")}</i>
            });
            // As many tags as there is room for, the others counted; only their number in a narrow list
            let (first_tags, left) = tags_shown(&l.tags, here.as_deref(), room);
            let all = first_tags.len() + left;
            let tags = first_tags.into_iter().map(|t| { let color = ctx.tag_color(t); view! { <em class="tag" style=color>{t.to_string()}</em> } }).collect_view();
            let more = (left > 0).then(|| view! { <em class="tag left">{format!("+{left}")}</em> });
            let number = (all > 0).then(|| view! { <em class="tag number">{icon("tag_mail")}{all}</em> });
            let names = l.tags.join(", ");
            let account = named.then(|| view! { <small class="of">{l.account.clone()}</small> });
            let (who, subject) = (l.who.clone(), l.subject.clone());
            let (id, again, base) = (l.id.clone(), l.id, l.class);
            let at = move || ctx.row_at.get() == row;
            let class = move || format!("{base}{}{}", if at() { " at" } else { "" }, if ctx.picked.with(|p| p.contains(&id)) { " picked" } else { "" });
            view! {
                <div class=class id=format!("mail-{row}") role="option"  aria-label=l.spoken aria-selected=move || ctx.picked.with(|p| p.contains(&again)).to_string() aria-current=move || at().then_some("true") aria-setsize=count.to_string() aria-posinset=(row + 1).to_string() style=move || format!("top: {}px; height: {}px", row as f64 * tall(), tall())
                    on:pointerdown=move |ev| ctx.grab(row, &ev)
                    on:contextmenu=move |ev| ctx.mail_menu(&ev, row)
                    on:click=move |ev| { if ctx.drag.moving.get_untracked() { /* The end of a drag */ } else if ev.shift_key() { ctx.pick(row, true); } else { ctx.row_at.set(row); if ev.ctrl_key() || ev.meta_key() { actions::open_row_in_tab(ctx); } else { actions::open(ctx); } } }>
                    {station}
                    <span class="who">{triangle}<b title=who>{l.who}</b>{number_of}</span>
                    <span class="what"><strong title=subject>{l.subject}</strong><span>{l.extract}</span></span>
                    <span class="marks">{l.marks.into_iter().map(icon).collect_view()}</span><span class="labels" title=names>{account}{tags}{more}{number}</span><span class="date">{l.date}</span>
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
            <Show when=move || total() == 0 && !ctx.setup.with(|s| s.accounts.is_empty())><Nothing/></Show>
        </div>
    }
}

/// In place of the mails: they are being read, could not be, or there are none.
#[component]
fn Nothing() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    // Another phrase for each folder shown
    let luck = Memo::new(move |_| { ctx.source.track(); (js_sys::Math::random() * 1e6) as usize });
    move || match ctx.listing.get() {
        Listing::Loading => view! { <p class="empty waits" role="status">{ctx.t("mails_loading")}</p> }.into_any(),
        Listing::Failed => view! { <div class="empty" role="alert"><p>{ctx.t("mails_failed")}</p><button on:click=move |_| { ctx.listing.set(Listing::Loading); ctx.run(ctx.refresh()); }>{ctx.t("try_again")}</button></div> }.into_any(),
        Listing::Ready => view! { <p class="empty">{ctx.setup.with(|s| ctx.source.with(|source| ctx.folders.with(|f| nothing(&s.texts, &s.phrases, luck.get(), source, f))))}</p> }.into_any(),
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
        view! { <button aria-pressed=chosen title=label on:click=move |_| { ctx.show(source.clone()); actions::to_mails(ctx); }>{what}</button> }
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
