//! The text of the mail written: a text area over the same text in colour, both
//! showing what the editor of `mince_core` holds. The area has the keyboard; the cursor and
//! the selection seen are those of the text in colour, whose headings are bigger.

mod mouse;
mod pictures;

use crate::popup::{AskFor, Popup};
use crate::state::Ctx;
use crate::{keys, piece};
use leptos::prelude::*;
use mince_core::editor::{Editor, Mode, Vi};
use mince_core::highlight::Marks;
use mince_core::keybindings::EditorAction;
use mince_core::wire::Setup;
use web_sys::HtmlTextAreaElement;

/// The editor set as the profile and the settings ask.
pub fn follow(e: &mut Editor, s: &Setup) {
    e.prefs.emacs_mark = s.keybindings.base == "emacs";
    e.prefs.numbers = s.settings.line_numbers;
    if s.keybindings.is_vi() != e.vi.is_some() { e.vi = s.keybindings.is_vi().then(Vi::default); }
}

/// The room left around the cursor when the text scrolls to it, in pixels.
const AROUND: f64 = 8.0;

fn area() -> Option<HtmlTextAreaElement> { keys::active(".edit-layer") }

thread_local! {
    /// The key just pressed: the text area may have moved its cursor by itself.
    static KEY: std::cell::RefCell<Option<web_sys::KeyboardEvent>> = const { std::cell::RefCell::new(None) };
    /// An accent waits for its letter, or a word is being chosen: the area holds what is not written yet.
    /// Nothing may touch it until then: the accent would be written alone, before the letter that has it.
    static COMPOSING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The text of the area given to the editor, when it is another one.
fn retype(ctx: Ctx, text: &str) {
    if !ctx.editor.with_untracked(|e| e.as_ref().is_some_and(|e| e.shown() != text)) { return; }
    ctx.editor.update(|e| if let Some(e) = e { e.retype(text); });
}

/// The key just pressed was left to the text area.
fn left_to_area(key: Option<&web_sys::KeyboardEvent>) -> bool { key.is_some_and(|k| !k.default_prevented()) }

/// The selection of the text area, when it is another one.
fn select(area: &HtmlTextAreaElement, mark: usize, cursor: usize) {
    let (from, to) = (mark.min(cursor) as u32, mark.max(cursor) as u32);
    if (area.selection_start().ok().flatten(), area.selection_end().ok().flatten()) == (Some(from), Some(to)) { return; }
    let _ = area.set_selection_range_with_direction(from, to, if cursor < mark { "backward" } else { "forward" });
}

/// The editor and the text area made the same. The editor is right, but for a key the area has
/// just done: WebKit forgets a selection of the area once the text in colour is drawn again.
fn settle(ctx: Ctx, area: &HtmlTextAreaElement) {
    if COMPOSING.get() { return; }
    if KEY.with_borrow(|k| left_to_area(k.as_ref())) { return look(ctx, area); }
    let at = ctx.editor.with_untracked(|e| e.as_ref().map(|e| (e.to_shown(e.mark.filter(|_| !e.prefs.emacs_mark).unwrap_or(e.cursor)), e.to_shown(e.cursor))));
    if let Some((mark, cursor)) = at { select(area, mark, cursor); }
}

/// The cursor and the selection of the text area given to the editor.
fn look(ctx: Ctx, area: &HtmlTextAreaElement) {
    if COMPOSING.get() { return; }
    let (Ok(Some(a)), Ok(Some(b))) = (area.selection_start(), area.selection_end()) else { return };
    let backward = area.selection_direction().ok().flatten().as_deref() == Some("backward");
    let (mark, cursor) = if backward { (b, a) } else { (a, b) };
    let kept = ctx.editor.with_untracked(|e| e.as_ref().is_none_or(|e| {
        // Vi's visual mode and Emacs' mark are not a selection of the area
        (e.commands() || e.prefs.emacs_mark) && a == b && e.to_shown(e.cursor) == cursor as usize
    }));
    if !kept { ctx.editor.update(|e| if let Some(e) = e { e.select_shown(mark as usize, cursor as usize); }); }
}

/// A key pressed in the text, before it does its work; then what the area made of it, without
/// waiting for the key to be let go: it may be held down.
pub fn pressed(ctx: Ctx, ev: &web_sys::KeyboardEvent) {
    let Some(a) = area() else { return };
    settle(ctx, &a);
    KEY.set(Some(ev.clone()));
    request_animation_frame(move || if left_to_area(KEY.take().as_ref()) { look(ctx, &a); });
}

/// The lines in view, to go a page down.
fn page(area: &HtmlTextAreaElement) -> usize {
    let height = area.closest(".editor").ok().flatten().map_or(400, |e| e.client_height());
    (f64::from(height) / 24.0).max(2.0) as usize
}

/// The text scrolled as little as needed to see the cursor. The browser does not: at the end
/// of a line it is an empty piece, whose height it forgets.
fn keep_in_view() {
    let Ok(Some(caret)) = document().query_selector(".hl-layer .caret") else { return };
    let Ok(Some(view)) = caret.closest(".editor") else { return };
    let (c, v) = (caret.get_bounding_client_rect(), view.get_bounding_client_rect());
    let by = if c.top() < v.top() { c.top() - v.top() - AROUND } else if c.bottom() > v.bottom() { c.bottom() - v.bottom() + AROUND } else { return };
    view.set_scroll_top(view.scroll_top() + by as i32);
}

/// `f` done by the editor, then what it changed shown.
pub fn change<T: Default>(ctx: Ctx, f: impl FnOnce(&mut Editor) -> T) -> T {
    let area = area();
    if let Some(a) = &area { settle(ctx, a); }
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

/// The text in colour, a block for each line not folded.
fn drawn(e: &Editor, files: &[String], pictures: pictures::Pictures) -> String {
    let mut images = e.pictures(files);
    let marks = Marks { found: e.matches(), current: e.search.as_ref().and_then(|s| s.current), region: e.vi_selected().or(e.region()), caret: Some(e.cursor) };
    e.runs(&marks).iter().zip(e.lines_shown()).enumerate().filter(|(_, (_, (hidden, _)))| !hidden).map(|(n, (line, (_, folded)))| {
        let line: String = line.iter().map(|r| piece(&r.class, &r.text)).collect();
        format!("<div class=\"ln{}\" data-n=\"{}\">{line}<br>{}</div>", if folded { " folded" } else { "" }, n + 1, pictures.under(std::mem::take(&mut images[n]).into_iter().map(|i| files[i].clone())))
    }).collect()
}

#[component]
pub fn EditorView() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Textarea>::new();
    let pictures = pictures::Pictures::new(ctx);
    let files = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().map(|w| w.draft.attachments.clone()).unwrap_or_default()));
    let colours = move || files.with(|files| ctx.editor.with(|e| e.as_ref().map(|e| drawn(e, files, pictures)).unwrap_or_default()));
    // The text area follows the editor
    Effect::new(move |_| {
        let shown = ctx.editor.with(|e| e.as_ref().map(|e| (e.shown(), e.to_shown(e.cursor), e.mark.filter(|_| !e.prefs.emacs_mark).map(|m| e.to_shown(m)))));
        let (Some(area), Some((text, cursor, mark))) = (node.get(), shown) else { return };
        if COMPOSING.get() { return; }
        if area.value() != text { area.set_value(&text); }
        select(&area, mark.unwrap_or(cursor), cursor);
        request_animation_frame(keep_in_view);
    });
    let mouse = mouse::Mouse::default();
    // All of it, by the menu of the right button
    let selected = move |_| if let Some(a) = area() && a.selection_start() != a.selection_end() { look(ctx, &a); };
    let mode = move || ctx.editor.with(|e| e.as_ref().and_then(Editor::vi_mode)).map(|m| ctx.t(match m { Mode::Normal => "mode_normal", Mode::Insert => "mode_insert", _ => "mode_visual" }));
    view! {
        <div class="editor" class:numbers=move || ctx.setup.with(|s| s.settings.line_numbers) class:commands=move || ctx.editor.with(|e| e.as_ref().is_some_and(Editor::commands))>
            <style>{move || pictures.style()}</style>
            <div class="layers">
                <textarea class="edit-layer" node_ref=node spellcheck="false" aria-label=move || ctx.t(if ctx.editing_file() { "file_text" } else { "mail_text" })
                    on:input=move |ev| if !COMPOSING.get() { retype(ctx, &event_target_value(&ev)); }
                    on:compositionstart=move |_| COMPOSING.set(true)
                    on:compositionend=move |ev| { COMPOSING.set(false); retype(ctx, &event_target_value(&ev)); }
                    on:blur=move |_| COMPOSING.set(false)
                    on:pointerdown=move |ev| if let Some(a) = node.get_untracked() { let _ = a.set_pointer_capture(ev.pointer_id()); }
                    on:mousedown=move |ev| if let Some(a) = node.get_untracked() { mouse.press(ctx, &a, &ev); }
                    on:mousemove=move |ev| if let Some(a) = node.get_untracked() { mouse.drag(ctx, &a, &ev); }
                    on:paste=move |ev| if let Some(a) = node.get_untracked() { mouse.paste(ctx, &a, &ev); }
                    on:select=selected on:mouseup=move |_| mouse.release()></textarea>
                <div class="hl-layer" aria-hidden="true" inner_html=colours></div>
            </div>
        </div>
        <div class="mode">{mode}</div>
    }
}
