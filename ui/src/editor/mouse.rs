//! The mouse on the text written. The text area knows letters of one size only, and the
//! headings are bigger: the place under the mouse is read in the text drawn in colour.

use super::{look, settle, KEY};
use crate::state::Ctx;
use js_sys::{Function, Reflect};
use leptos::prelude::*;
use mince_core::editor::Editor;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{ClipboardEvent, Element, Event, HtmlTextAreaElement, MouseEvent, Node};

/// The end of the selection that stays while the mouse is pressed.
#[derive(Clone, Copy, Default)]
pub struct Mouse { from: StoredValue<Option<u32>>, middle: StoredValue<Option<u32>> }

fn units(n: &Node) -> u32 { n.text_content().unwrap_or_default().encode_utf16().count() as u32 }

/// The node and the place in it at this point of the window; web-sys has no name for it.
fn node_at(x: f32, y: f32) -> Option<(Node, u32)> {
    let document = document();
    let find: Function = Reflect::get(&document, &"caretRangeFromPoint".into()).ok()?.dyn_into().ok()?;
    let range = find.call2(&document, &x.into(), &y.into()).ok()?;
    let get = |name: &str| Reflect::get(&range, &JsValue::from_str(name)).ok();
    Some((get("startContainer")?.dyn_into().ok()?, get("startOffset")?.as_f64()? as u32))
}

/// The place of the text shown under the mouse, in the units of the text area.
fn place(area: &HtmlTextAreaElement, ev: &MouseEvent) -> Option<u32> {
    let layers = area.parent_element()?;
    let view = layers.closest(".editor").ok()??.get_bounding_client_rect();
    // Out of the frame, the line at its edge: the text scrolls to it
    let y = f64::from(ev.client_y()).clamp(view.top() + 1.0, view.bottom() - 2.0);
    let lines = layers.query_selector_all(".hl-layer > .ln").ok()?;
    let line = |i: u32| lines.item(i).and_then(|n| n.dyn_into::<Element>().ok());
    // Under the last line, it is the last one
    let mut start = 0;
    let mut here = None;
    for i in 0..lines.length() {
        let l = line(i)?;
        let after = line(i + 1).is_some_and(|next| next.get_bounding_client_rect().top() <= y);
        if !after { here = Some(l); break; }
        start += units(&l) + 1;
    }
    let here = here?;
    let bounds = here.get_bounding_client_rect();
    layers.class_list().add_1("pointed").ok()?;
    let found = node_at(ev.client_x() as f32, y.clamp(bounds.top() + 1.0, bounds.bottom() - 1.0) as f32);
    layers.class_list().remove_1("pointed").ok()?;
    let inside = found.filter(|(n, _)| here.contains(Some(n))).map(|(node, offset)| before(&here, &node, offset));
    // In the margin: the end of the line on its right, else its start
    Some(start + inside.unwrap_or(if f64::from(ev.client_x()) > bounds.left() { units(&here) } else { 0 }))
}

/// What `line` has before the place `offset` of `node`.
fn before(line: &Element, node: &Node, offset: u32) -> u32 {
    let children = |n: &Node, count: u32| (0..count).filter_map(|i| n.child_nodes().item(i)).map(|c| units(&c)).sum::<u32>();
    let mut all = if node.node_type() == Node::TEXT_NODE { offset } else { children(node, offset) };
    let mut at = node.clone();
    while !at.is_same_node(Some(line)) {
        let mut previous = at.previous_sibling();
        while let Some(p) = previous { all += units(&p); previous = p.previous_sibling(); }
        let Some(parent) = at.parent_node() else { break };
        at = parent;
    }
    all
}

fn select(ctx: Ctx, area: &HtmlTextAreaElement, from: u32, to: u32) {
    KEY.set(None);
    super::select(area, from as usize, to as usize);
    look(ctx, area);
}

impl Mouse {
    pub fn press(self, ctx: Ctx, area: &HtmlTextAreaElement, ev: &MouseEvent) {
        settle(ctx, area);
        // The menu of the right button is about what is selected
        if ev.button() == 2 { ev.prevent_default(); let _ = area.focus(); return; }
        let Some(at) = place(area, ev) else { return };
        // The middle one pastes there: see `paste`
        if ev.button() == 1 { self.middle.set_value(Some(at)); return; }
        ev.prevent_default();
        let _ = area.focus();
        let (a, b) = (area.selection_start().ok().flatten().unwrap_or(at), area.selection_end().ok().flatten().unwrap_or(at));
        let backward = area.selection_direction().ok().flatten().as_deref() == Some("backward");
        let whole = |find: fn(&Editor, usize) -> (usize, usize)| ctx.editor.with_untracked(|e| e.as_ref().map_or((at, at), |e| { let (a, b) = find(e, at as usize); (a as u32, b as u32) }));
        let (from, to) = match ev.detail() {
            _ if ev.shift_key() => (if backward { b } else { a }, at),
            2 => whole(Editor::word_shown),
            n if n > 2 => whole(Editor::line_shown),
            _ => (at, at),
        };
        self.from.set_value(Some(from));
        select(ctx, area, from, to);
    }

    pub fn drag(self, ctx: Ctx, area: &HtmlTextAreaElement, ev: &MouseEvent) {
        let Some(from) = self.from.get_value() else { return };
        // Let go out of the window
        if ev.buttons() & 1 == 0 { return self.release(); }
        // The second press of a word keeps it, until the mouse moves
        if ev.movement_x() == 0 && ev.movement_y() == 0 { return; }
        if let Some(at) = place(area, ev) { select(ctx, area, from, at); }
    }

    pub fn release(self) { self.from.set_value(None); }

    /// What the middle button pastes goes where it was pressed.
    pub fn paste(self, ctx: Ctx, area: &HtmlTextAreaElement, ev: &Event) {
        let Some(at) = self.middle.get_value() else { return };
        self.middle.set_value(None);
        let Some(text) = ev.dyn_ref::<ClipboardEvent>().and_then(ClipboardEvent::clipboard_data).and_then(|d| d.get_data("text/plain").ok()) else { return };
        ev.prevent_default();
        select(ctx, area, at, at);
        let _ = area.set_range_text_with_start_and_end(&text.replace("\r\n", "\n"), at, at);
        let text = area.value();
        ctx.editor.update(|e| if let Some(e) = e { e.retype(&text); });
    }
}
