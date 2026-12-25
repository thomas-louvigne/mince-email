//! The actions of the shortcuts, of the menus and of the buttons.

use crate::api::ask;
use crate::popup::{AskFor, Command, Popup};
use crate::state::{Ctx, Focus};
use crate::{attachments, compose, editor, frames, reader};
use leptos::prelude::*;
use mince_core::keybindings::{AppAction, ComposeAction, ContactAction, EditorAction, MailAction, Place, ViAction};
use mince_core::list::key_of;
use mince_core::mail::FolderKind;
use mince_core::wire::{Action, Source};
use mince_core::Settings;
use serde_json::json;

/// The action `id` done; false when the key is to do its usual work.
pub fn run(ctx: Ctx, place: Place, id: &str, token: &str) -> bool {
    match place {
        Place::App => if let Some(a) = AppAction::from_id(id) { app(ctx, a) },
        Place::Mail => match MailAction::from_id(id) {
            // The arrows go through the mail read, the other keys to the one beside
            Some(MailAction::Next) if token == "ArrowDown" => step(ctx, 1),
            Some(MailAction::Previous) if token == "ArrowUp" => step(ctx, -1),
            Some(a) => mail(ctx, a),
            None => {}
        },
        Place::Contacts => if let Some(a) = ContactAction::from_id(id) { ctx.contact(a) },
        Place::Compose => if let Some(a) = ComposeAction::from_id(id) { compose(ctx, a) },
        Place::Editor => if let Some(a) = EditorAction::from_id(id) { return editor::act(ctx, a, token); },
        Place::Vi => if let Some(a) = ViAction::from_id(id) { editor::change(ctx, |e| e.vi_command(a)); },
    }
    true
}

/// Whether `action` waits for a first account.
pub fn lacks_account(ctx: Ctx, action: AppAction) -> bool { action.needs_account() && ctx.setup.with(|s| s.accounts.is_empty()) }

pub fn app(ctx: Ctx, action: AppAction) {
    let in_contacts = untrack(|| ctx.in_contacts());
    if action == AppAction::Sync && in_contacts { return ctx.sync_contacts(); }
    if untrack(|| lacks_account(ctx, action)) { return ctx.fail_with("error_no_account", ""); }
    // What they show is in the mailbox
    if in_contacts && matches!(action, AppAction::Search | AppAction::NextAccount) { ctx.go_tab(0); }
    match action {
        AppAction::Compose => ctx.new_mail(),
        AppAction::Search => ctx.popup.set(Some(Popup::Ask(AskFor::Search, String::new()))),
        AppAction::CommandList => ctx.popup.set(Some(Popup::Commands)),
        AppAction::ShowShortcuts => ctx.popup.set(Some(Popup::Shortcuts)),
        AppAction::Sync => ctx.run(ask("sync", json!({}))),
        AppAction::NextAccount => next_account(ctx),
        AppAction::NextRegion => region(ctx, true),
        AppAction::PreviousRegion => region(ctx, false),
        AppAction::ToggleBeside => ctx.run(ctx.set_settings(ctx.setup.with_untracked(|s| Settings { beside: !s.settings.beside, ..s.settings.clone() }))),
        AppAction::OpenContacts => ctx.open_contacts(),
        AppAction::OpenSettings => ctx.open_settings(false),
        AppAction::NextTab => ctx.go_tab(ctx.tabs.with_untracked(|t| t.beside(true))),
        AppAction::PreviousTab => ctx.go_tab(ctx.tabs.with_untracked(|t| t.beside(false))),
        AppAction::NewVersion => ctx.run(ctx.look_for_version()),
        AppAction::Close => close(ctx),
        AppAction::Quit => ctx.run(ctx.quit()),
    }
}

pub fn compose(ctx: Ctx, action: ComposeAction) {
    let file = ctx.editing_file();
    if file && action != ComposeAction::SaveDraft { return; }
    match action {
        ComposeAction::Send => ctx.run(ctx.send()),
        ComposeAction::SaveDraft => ctx.run(async move { if ctx.save_draft().await? && !file { ctx.say(ctx.t("draft_saved")); } Ok(()) }),
        ComposeAction::Attach => ctx.run(ctx.attach()),
        ComposeAction::ToggleHtml => ctx.writing.update(|w| if let Some(w) = w { w.draft.html = !w.draft.html; }),
        ComposeAction::ToggleFormat => ctx.switch_format(),
        ComposeAction::InsertImage => ctx.run(ctx.insert_image()),
        ComposeAction::ShowCopies => ctx.show_copies(),
        ComposeAction::ChooseSignature => if ctx.setup.with_untracked(|s| s.signatures.is_empty()) { ctx.fail_with("no_signature", ""); } else { compose::focus_soon("select.signature"); },
        ComposeAction::NextSender => ctx.next_sender(),
    }
}

pub fn mail(ctx: Ctx, action: MailAction) {
    match action {
        MailAction::Next => beside(ctx, 1),
        MailAction::Previous => beside(ctx, -1),
        MailAction::First => step(ctx, isize::MIN),
        MailAction::Last => step(ctx, isize::MAX),
        MailAction::ScrollDown => page(ctx, 1),
        MailAction::ScrollUp => page(ctx, -1),
        MailAction::Open => open(ctx),
        MailAction::OpenInTab => if let Some(e) = ctx.current() { ctx.run(ctx.open_in_tab(e.id)); },
        MailAction::ToggleThread => toggle_thread(ctx, ctx.row_at.get_untracked()),
        MailAction::Delete if ctx.source.get_untracked() == Source::Drafts && ctx.focus.get_untracked() == Focus::Mails => {
            if let Some(d) = ctx.drafts.with_untracked(|d| d.get(ctx.row_at.get_untracked()).cloned()) { ctx.popup.set(Some(Popup::Confirm(ctx.t("draft_delete"), Command::DeleteDraft(d.file)))); }
        }
        MailAction::Delete => ctx.delete(),
        MailAction::Reply => answer(ctx, "reply", false),
        MailAction::ReplyAll => answer(ctx, "reply", true),
        MailAction::Forward => answer(ctx, "forward", false),
        MailAction::Archive => ctx.do_to_targets(|_| Action::Archive),
        MailAction::ToggleRead => ctx.do_to_targets(|m| Action::Seen(m.iter().any(|e| !e.flags.seen))),
        MailAction::MarkRead => ctx.do_to_targets(|_| Action::Seen(true)),
        MailAction::MarkUnread => ctx.do_to_targets(|_| Action::Seen(false)),
        MailAction::ToggleStar => ctx.do_to_targets(|m| Action::Star(!m.iter().any(|e| e.flags.starred))),
        MailAction::Move => ctx.choose_folder(),
        MailAction::Tag => ctx.choose_tag(),
        MailAction::NewFolder => ctx.popup.set(Some(Popup::Ask(AskFor::Folder(ctx.account(), None), String::new()))),
        MailAction::NotSpam => ctx.not_spam(),
        MailAction::Spam => ctx.do_to_targets(|_| Action::Spam),
        MailAction::DeleteAllSpam => ctx.delete_all_spam(ctx.source.get_untracked()),
        MailAction::EmptyTrash => ctx.empty_trash(ctx.source.get_untracked()),
        MailAction::FolderMenu => ctx.menu_of_source(),
        MailAction::Select => { ctx.pick(ctx.row_at.get_untracked(), false); step(ctx, 1); }
        MailAction::SelectAll => ctx.pick_all(),
        MailAction::Undo => ctx.undo(),
        MailAction::SaveAsFile => if let Some(e) = ctx.current() { save(ctx, "keep", json!({ "id": e.id })); },
        MailAction::SaveAttachments => if let Some(e) = ctx.current() { attachments::save(ctx, e.id, None); },
        MailAction::ShowInFolder => attachments::show_first(ctx),
        MailAction::LoadImages => if let Some(id) = ctx.opened.with_untracked(|o| o.as_ref().map(|o| o.mail.envelope.id.clone())) { ctx.run(ctx.read(id, true)); },
        MailAction::AlwaysLoadImages => always_show_images(ctx),
        MailAction::Find => app(ctx, AppAction::Search),
    }
}

/// The images of who sent the mail in use shown, now and from now on.
fn always_show_images(ctx: Ctx) {
    let Some(id) = ctx.current().map(|e| e.id) else { return };
    ctx.run(async move {
        let sender: String = ask("always_show_images", json!({ "id": id })).await?;
        ctx.load_setup().await?;
        if ctx.opened.with_untracked(|o| o.as_ref().is_some_and(|o| o.mail.envelope.id == id)) { ctx.load(id, true).await?; }
        ctx.succeed(ctx.with_values("images_always", &[("sender", &sender)]));
        Ok(())
    });
}

/// Files written by the command `cmd`, which says where.
fn save(ctx: Ctx, cmd: &'static str, args: serde_json::Value) {
    ctx.run(async move {
        let path: String = ask(cmd, args).await?;
        ctx.say(ctx.with_values("saved_in", &[("path", &path)]));
        Ok(())
    });
}

fn answer(ctx: Ctx, cmd: &'static str, all: bool) {
    let Some(e) = ctx.current() else { return };
    ctx.run(async move { let draft = ask(cmd, json!({ "id": e.id, "all": all })).await?; ctx.compose(draft, None).await });
}

/// A page further in the list when it has the keyboard, else in the mail.
fn page(ctx: Ctx, n: isize) {
    if ctx.focus.get_untracked() == Focus::Mails { step(ctx, n * ctx.page.get_value() as isize); } else { reader::scroll(n as f64 * 0.8); }
}

/// The keyboard to the list, what was pressed being done.
pub fn to_mails(ctx: Ctx) {
    ctx.focus.set(Focus::Mails);
    compose::focus_soon(".mails");
}

/// The cursor moved by `n` in the part with the keyboard.
fn step(ctx: Ctx, n: isize) {
    match ctx.focus.get_untracked() {
        Focus::Reader => reader::scroll(match n { isize::MIN => -1e9, isize::MAX => 1e9, n => n as f64 * 0.1 }),
        Focus::Folders | Focus::Thread | Focus::Attachments => frames::step(n),
        _ => ctx.row_at.update(|at| *at = (*at as isize).saturating_add(n).clamp(0, ctx.lines().saturating_sub(1) as isize) as usize),
    }
}

/// The mail of the next line of the list (`n` is 1) or of the one before (-1), read when one is.
fn beside(ctx: Ctx, n: isize) {
    if ctx.focus.get_untracked() != Focus::Reader { return step(ctx, n); }
    let to = ctx.row_at.get_untracked().saturating_add_signed(n);
    if ctx.source.get_untracked() == Source::Drafts || to == ctx.row_at.get_untracked() || to >= ctx.lines() { return; }
    ctx.row_at.set(to);
    open(ctx);
}

/// The mail of the line of the cursor in a tab; a draft is opened as usual.
pub fn open_row_in_tab(ctx: Ctx) {
    if ctx.source.get_untracked() == Source::Drafts { open(ctx); } else if let Some(e) = ctx.selected() { ctx.run(ctx.open_in_tab(e.id)); }
}

/// The line of the cursor opened.
pub fn open(ctx: Ctx) {
    if ctx.source.get_untracked() == Source::Drafts {
        let draft = ctx.drafts.with_untracked(|d| d.get(ctx.row_at.get_untracked()).cloned());
        if let Some(d) = draft { ctx.run(ctx.compose(d.draft, Some(d.file))); }
    } else if let Some(e) = ctx.selected() { ctx.run(ctx.read(e.id, false)); }
}

pub fn toggle_thread(ctx: Ctx, row: usize) {
    let key = ctx.mails.with_untracked(|m| ctx.rows.with_untracked(|r| key_of(m, row, r)));
    let Some(key) = key.filter(|_| ctx.setup.with_untracked(|s| s.settings.conversations)) else { return };
    // Folded, the cursor goes to the line of the conversation
    let head = ctx.rows.with_untracked(|r| (0..=row).rev().find(|&i| r.get(i).is_some_and(|r| r.count > 0))).unwrap_or(0);
    ctx.row_at.set(head);
    ctx.unfolded.update(|u| if !u.remove(&key) { u.insert(key); });
}

fn next_account(ctx: Ctx) {
    let inboxes: Vec<(String, String)> = ctx.folders.with_untracked(|f| f.iter().filter(|f| f.kind == FolderKind::Inbox).map(|f| (f.account.clone(), f.name.clone())).collect());
    let mut stops: Vec<Source> = inboxes.into_iter().map(|(account, name)| Source::Folder { account, name }).collect();
    if stops.len() > 1 { stops.insert(0, Source::Inboxes); }
    let here = stops.iter().position(|s| *s == ctx.source.get_untracked()).map_or(0, |i| i + 1);
    if let Some(next) = stops.get(here % stops.len().max(1)).cloned() {
        ctx.show(next);
        if ctx.focus.get_untracked() == Focus::Folders { to_mails(ctx); }
    }
}

/// The mail written closed, else the tab, the mail read, else the results of a search.
/// Back to the list of the mails; the tab of a mail stays open.
pub fn to_list(ctx: Ctx) {
    if ctx.tabs.with_untracked(|t| t.at()) > 0 { ctx.go_tab(0); }
    // Beside the list, the mail read hides nothing
    if ctx.setup.with_untracked(|s| !s.settings.beside) { ctx.opened.set(None); }
    if untrack(|| ctx.writing_here()) { return; }
    ctx.focus.set(Focus::Mails);
    compose::focus_soon(".mails");
}

pub fn close(ctx: Ctx) {
    let tab = ctx.tabs.with_untracked(|t| t.at());
    if untrack(|| ctx.writing_here()) { ctx.run(ctx.close_compose()); }
    else if tab > 0 { ctx.run(ctx.close_tab(tab)); }
    else if ctx.opened.with_untracked(Option::is_some) { ctx.opened.set(None); ctx.focus.set(Focus::Mails); compose::focus_soon(".mails"); }
    else if matches!(ctx.source.get_untracked(), Source::Search(_)) { ctx.leave_search(); }
}

/// The keyboard to the next part shown, or the one before.
fn region(ctx: Ctx, forward: bool) {
    let parts = frames::regions();
    let here = parts.iter().position(|(f, _)| *f == ctx.focus.get_untracked()).unwrap_or(0);
    if let Some((focus, element)) = parts.get((here + if forward { 1 } else { parts.len().max(1) - 1 }) % parts.len().max(1)) {
        ctx.focus.set(*focus);
        let _ = element.focus();
    }
}
