//! The text of the mail written: a text area over the same text in colour, both
//! showing what the editor of `mince_core` holds.

use crate::popup::{AskFor, Popup};
use crate::state::Ctx;
use crate::{keys, piece};
use leptos::prelude::*;
use mince_core::editor::{Editor, Mode, Vi};
use mince_core::highlight::{runs, Marks};
use mince_core::keybindings::EditorAction;
use mince_core::wire::Setup;
use mince_core::Format;
use web_sys::HtmlTextAreaElement;

/// The editor set as the profile and the settings ask.
pub fn follow(e: &mut Editor, s: &Setup) {
    e.prefs.emacs_mark = s.keybindings.base == "emacs";
    e.prefs.numbers = s.settings.line_numbers;
    if s.keybindings.is_vi() != e.vi.is_some() { e.vi = s.keybindings.is_vi().then(Vi::default); }
}

fn area() -> Option<HtmlTextAreaElement> { keys::active(".edit-layer") }

/// The cursor and the selection of the text area given to the editor.
fn look(ctx: Ctx, area: &HtmlTextAreaElement) {
    let (Ok(Some(a)), Ok(Some(b))) = (area.selection_start(), area.selection_end()) else { return };
    let backward = area.selection_direction().ok().flatten().as_deref() == Some("backward");
    let (mark, cursor) = if backward { (b, a) } else { (a, b) };
    let kept = ctx.editor.with_untracked(|e| e.as_ref().is_none_or(|e| {
        // Vi's visual mode and Emacs' mark are not a selection of the area
        (e.commands() || e.prefs.emacs_mark) && a == b && e.to_shown(e.cursor) == cursor as usize
    }));
    if !kept { ctx.editor.update(|e| if let Some(e) = e { e.select_shown(mark as usize, cursor as usize); }); }
}

/// The lines in view, to go a page down.
fn page(area: &HtmlTextAreaElement) -> usize {
    let height = area.closest(".editor").ok().flatten().map_or(400, |e| e.client_height());
    (f64::from(height) / 24.0).max(2.0) as usize
}

/// `f` done by the editor, then what it changed shown.
pub fn change<T: Default>(ctx: Ctx, f: impl FnOnce(&mut Editor) -> T) -> T {
    let area = area();
    if let Some(a) = &area { look(ctx, a); }
    let mut result = T::default();
    let mut said = (None, None);
    ctx.editor.update(|e| if let Some(e) = e { result = f(e); said = (e.clipboard.take(), e.message.take()); });
    if let Some(text) = said.0 { let _ = window().navigator().clipboard().write_text(&text); }
    if let Some(text) = said.1 { ctx.say(text); }
    if let Some(query) = ctx.editor.with_untracked(|e| e.as_ref().and_then(|e| e.search.as_ref().map(|s| s.query.clone()))) { ctx.say(format!("{}: {query}", ctx.t("action_find"))); }
    result
}

pub fn commands(ctx: Ctx) -> bool { ctx.editor.with_untracked(|e| e.as_ref().is_some_and(Editor::commands)) }

pub fn waits(ctx: Ctx, token: &str, typed: Option<char>) -> bool {
    let pending = ctx.chord.with_value(|c| c.pending());
    let concerned = ctx.editor.with_untracked(|e| e.as_ref().is_some_and(|e| e.zap || e.search.is_some() || e.vi.is_some()));
    concerned && change(ctx, |e| ctx.setup.with_untracked(|s| e.waits(token, typed, &s.keybindings, pending)))
}

/// A key that is no shortcut; false for those the text area does by itself.
pub fn plain_key(ctx: Ctx, token: &str, typed: Option<char>) -> bool {
    if commands(ctx) { return typed.is_some() || matches!(token, "Enter" | "Backspace" | "Delete" | "Tab"); }
    let marked = ctx.editor.with_untracked(|e| e.as_ref().is_some_and(|e| e.prefs.emacs_mark && e.mark.is_some()));
    let moves = ["Arrow", "Home", "End", "Page"].iter().any(|k| token.trim_start_matches("shift+").starts_with(k));
    let ours = typed.is_some() || matches!(token, "Enter" | "shift+Enter" | "Backspace" | "shift+Backspace" | "Delete" | "Tab") || (marked && moves);
    let page = area().map_or(10, |a| page(&a));
    ours && change(ctx, |e| e.plain_key(token, typed, page))
}

/// An action of the editor; false when the key is to do its usual work.
pub fn act(ctx: Ctx, action: EditorAction, token: &str) -> bool {
    match action {
        // Those of the browser go through the clipboard of the system
        EditorAction::Copy | EditorAction::Cut | EditorAction::Paste | EditorAction::SelectAll => return false,
        EditorAction::Find => change(ctx, |e| e.find(true)),
        EditorAction::FindPrevious => change(ctx, |e| e.find(false)),
        EditorAction::InsertLink => {
            let target = change(ctx, |e| e.link_here().2);
            ctx.popup.set(Some(Popup::Ask(AskFor::Link, target)));
        }
        a => {
            let page = area().map_or(10, |a| page(&a));
            return change(ctx, |e| e.action(a.id(), page)) || plain_key(ctx, token, None);
        }
    }
    true
}

/// A link to `target` in place of the one under the cursor, or on the region.
pub fn link(ctx: Ctx, target: &str) {
    let target = target.trim();
    if target.is_empty() { return; }
    ctx.editor.update(|e| if let Some(e) = e {
        let (a, b, _, text) = e.link_here();
        let link = match e.format() {
            Format::Org => mince_core::edit::format_link(target, &text),
            Format::Markdown => format!("[{}]({target})", if text.is_empty() { target } else { &text }),
        };
        e.put(a, b, &link);
    });
}

/// The text in colour, a block for each line not folded.
fn drawn(e: &Editor) -> String {
    let marks = Marks { found: e.matches(), current: e.search.as_ref().and_then(|s| s.current), region: e.vi_selected().or(e.region().filter(|_| e.prefs.emacs_mark)), caret: Some(e.cursor) };
    runs(&e.text(), e.format(), &marks).iter().zip(e.lines_shown()).enumerate().filter(|(_, (_, (hidden, _)))| !hidden).map(|(n, (line, (_, folded)))| {
        let line: String = line.iter().map(|r| piece(&r.class, &r.text)).collect();
        format!("<div class=\"ln{}\" data-n=\"{}\">{line}<br></div>", if folded { " folded" } else { "" }, n + 1)
    }).collect()
}

#[component]
pub fn EditorView() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Textarea>::new();
    let colours = move || ctx.editor.with(|e| e.as_ref().map(drawn).unwrap_or_default());
    // The text area follows the editor
    Effect::new(move |_| {
        let shown = ctx.editor.with(|e| e.as_ref().map(|e| (e.shown(), e.to_shown(e.cursor), e.mark.filter(|_| !e.prefs.emacs_mark).map(|m| e.to_shown(m)))));
        let (Some(area), Some((text, cursor, mark))) = (node.get(), shown) else { return };
        if area.value() != text { area.set_value(&text); }
        let mark = mark.unwrap_or(cursor);
        let now = (area.selection_start().ok().flatten(), area.selection_end().ok().flatten());
        if now != (Some(mark.min(cursor) as u32), Some(mark.max(cursor) as u32)) {
            let _ = area.set_selection_range_with_direction(mark.min(cursor) as u32, mark.max(cursor) as u32, if cursor < mark { "backward" } else { "forward" });
        }
        request_animation_frame(|| if let Ok(Some(caret)) = document().query_selector(".hl-layer .caret") {
            let nearest = web_sys::ScrollIntoViewOptions::new();
            nearest.set_block(web_sys::ScrollLogicalPosition::Nearest);
            caret.scroll_into_view_with_scroll_into_view_options(&nearest);
        });
    });
    let moved = move || if let Some(a) = area() { look(ctx, &a); };
    let mode = move || ctx.editor.with(|e| e.as_ref().and_then(Editor::vi_mode)).map(|m| ctx.t(match m { Mode::Normal => "mode_normal", Mode::Insert => "mode_insert", _ => "mode_visual" }));
    view! {
        <div class="editor" class:numbers=move || ctx.setup.with(|s| s.settings.line_numbers) class:commands=move || ctx.editor.with(|e| e.as_ref().is_some_and(Editor::commands))>
            <div class="layers">
                <div class="hl-layer" aria-hidden="true" inner_html=colours></div>
                <textarea class="edit-layer" node_ref=node spellcheck="false" aria-label=move || ctx.t("mail_text")
                    on:input=move |ev| { let text = event_target_value(&ev); ctx.editor.update(|e| if let Some(e) = e { e.retype(&text); }); }
                    on:keyup=move |_| moved() on:mouseup=move |_| moved()></textarea>
            </div>
        </div>
        <div class="mode">{mode}</div>
    }
}
