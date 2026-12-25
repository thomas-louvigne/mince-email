//! The keyboard: each key of the window taken to the shortcuts, the same as in
//! the terminal.

use crate::state::{Ctx, Focus};
use crate::{actions, compose, editor};
use leptos::prelude::*;
use mince_core::keybindings::{MailAction, Place, Resolution};
use mince_core::tabs::Kind;
use wasm_bindgen::JsCast;
use web_sys::{Element, KeyboardEvent};

/// A key as the shortcuts write it (`ctrl+shift+k`); `None` for a modifier alone.
pub fn token(ev: &KeyboardEvent) -> Option<String> {
    let held = (ev.ctrl_key() || ev.alt_key() || ev.meta_key()) && !ev.get_modifier_state("AltGraph");
    let key = match ev.key().as_str() {
        // GTK has a key of its own for Shift and Tab
        _ if ev.code() == "Tab" => "Tab".into(),
        // An input method may keep the name of a key to itself: the key pressed tells it
        "Dead" | "Process" | "Unidentified" if held => of_code(&ev.code())?,
        k => k.to_string(),
    };
    let name = match key.as_str() {
        "Control" | "Shift" | "Alt" | "Meta" | "AltGraph" | "CapsLock" | "Dead" | "Process" | "Unidentified" => return None,
        " " => "space".to_string(),
        k if k.chars().count() == 1 => k.to_lowercase(),
        k => k.to_string(),
    };
    let altgr = ev.get_modifier_state("AltGraph");
    let mut out = String::new();
    // Ctrl is the Command key of a Mac; AltGr writes characters
    if (ev.ctrl_key() || ev.meta_key()) && !altgr { out.push_str("ctrl+"); }
    if ev.shift_key() { out.push_str("shift+"); }
    if ev.alt_key() && !altgr { out.push_str("alt+"); }
    // In a terminal, Shift is not told for what it writes: `?`, not `shift+?`
    if ev.shift_key() && key.chars().count() == 1 && !key.chars().all(char::is_alphabetic) && key != " " { out = out.replace("shift+", ""); }
    Some(out + &name)
}

/// The key at a place of the keyboard (`KeyA`, `Space`).
fn of_code(code: &str) -> Option<String> {
    if let Some(k) = code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")) { return Some(k.to_lowercase()); }
    Some(match code {
        "Space" => " ", "Minus" => "-", "Equal" => "=", "Comma" => ",", "Period" => ".", "Slash" => "/", "Semicolon" => ";",
        "Quote" => "'", "Backquote" => "`", "Backslash" => "\\", "BracketLeft" => "[", "BracketRight" => "]", _ => return None,
    }.into())
}

/// The character a key types, when it is only that.
pub fn typed(ev: &KeyboardEvent) -> Option<char> {
    let key = ev.key();
    let mut chars = key.chars();
    let altgr = ev.get_modifier_state("AltGraph");
    let alone = altgr || !(ev.ctrl_key() || ev.alt_key() || ev.meta_key());
    chars.next().filter(|_| chars.next().is_none() && alone)
}

pub fn listen(ctx: Ctx) {
    window_event_listener(leptos::ev::keydown, move |ev| on_key(ctx, &ev));
}

fn on_key(ctx: Ctx, ev: &KeyboardEvent) {
    crate::editor::pressed(ctx, ev);
    // A popup has its own keys
    if ev.is_composing() || ev.default_prevented() || ctx.popup.with_untracked(Option::is_some) { return; }
    let Some(token) = token(ev) else { return };
    // Mails are held by the mouse: Escape lets them go, the rest waits
    if ctx.drag.moving.get_untracked() { if token == "Escape" { ctx.drag.cancel(); } return ev.prevent_default(); }
    // Nothing has the keyboard while a mail is written, as when it has just opened: what is
    // typed is for it, not for the shortcuts of the list, one of which archives
    if document().active_element().is_none_or(|e| e.tag_name() == "BODY") && ctx.focus.get_untracked() == Focus::Compose && untrack(|| ctx.writing_here()) {
        compose::focus_now(ctx.writing.with_untracked(|w| w.as_ref().map_or(".edit-layer", |w| compose::first_field(&w.draft))));
    }
    let active = document().active_element();
    let is = |css: &str| active.as_ref().is_some_and(|e: &Element| e.matches(css).unwrap_or(false));
    let in_text = is(".edit-layer");
    if in_text && editor::waits(ctx, &token, typed(ev)) { ev.prevent_default(); return; }
    let places: &[Place] = if in_text { Place::TOGETHER[if editor::commands(ctx) { 2 } else { 1 }] }
        else if is(".compose *") { &[Place::App, Place::Compose] }
        else if is("input, select, textarea") || ctx.tabs.with_untracked(|t| *t.kind() == Kind::Settings) { &[Place::App] }
        else if untrack(|| ctx.in_contacts()) { Place::TOGETHER[3] }
        else { Place::TOGETHER[0] };
    // Enter and Space press the button with the focus
    if is("button, a, summary") && matches!(token.as_str(), "Enter" | "space") { return; }
    let resolution = ctx.setup.with_untracked(|s| ctx.chord.try_update_value(|c| c.step(&s.keybindings, places, &token)));
    match resolution.unwrap_or(Resolution::None) {
        Resolution::Action(place, id) => {
            ctx.quiet(place == Place::Mail && MailAction::from_id(&id).is_some_and(MailAction::only_moves));
            if actions::run(ctx, place, &id, &token) { ev.prevent_default(); }
        }
        Resolution::Pending(keys) => { ev.prevent_default(); ctx.say(format!("{keys} …")); }
        Resolution::Aborted => { ev.prevent_default(); ctx.status.set(Default::default()); }
        Resolution::None if token == "Escape" && untrack(|| ctx.in_contacts()) => if !ctx.leave_contact() { actions::close(ctx); },
        Resolution::None if token == "Escape" && ctx.focus.get_untracked() == Focus::Mails && ctx.picked.with_untracked(|p| !p.is_empty()) => ctx.picked.update(|p| p.clear()),
        Resolution::None if token == "Escape" && ctx.tabs.with_untracked(|t| t.at()) > 0 && !in_text => actions::close(ctx),
        Resolution::None if token == "Escape" && ctx.focus.get_untracked() == Focus::Reader => {
            if ctx.setup.with_untracked(|s| s.settings.beside) { ctx.focus.set(Focus::Mails); compose::focus_soon(".mails"); } else { actions::close(ctx); }
        }
        Resolution::None if token == "Escape" && !in_text && untrack(|| ctx.searching()) => { ctx.leave_search(); actions::to_mails(ctx); }
        Resolution::None => if in_text && editor::plain_key(ctx, &token, typed(ev)) { ev.prevent_default(); },
    }
}

/// The element with the keyboard, when it matches `css`.
pub fn active<T: JsCast>(css: &str) -> Option<T> { document().active_element().filter(|e| e.matches(css).unwrap_or(false))?.dyn_into().ok() }
