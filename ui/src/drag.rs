//! Mails dragged from the list to a folder. It is done with the pointer: the drag and
//! drop of the browser does not behave the same in every system's web view.

use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::list::dropped;
use mince_core::mail::{Envelope, MailId};
use mince_core::wire::{Action, Source};
use wasm_bindgen::JsCast;
use web_sys::{Element, PointerEvent};

/// So many pixels make a drag of a click.
const FAR: f64 = 6.0;
/// So close to the edge of the folders, they scroll.
const EDGE: f64 = 28.0;

#[derive(Clone, Copy, Default)]
pub struct Drag {
    /// The mails held by the pointer.
    held: RwSignal<Vec<Envelope>>,
    from: StoredValue<(f64, f64)>,
    /// Away from where they were taken.
    pub moving: RwSignal<bool>,
    at: RwSignal<(f64, f64)>,
    /// The account and the name of the folder under them.
    over: RwSignal<Option<(String, String)>>,
}

impl Drag {
    /// Nothing held any more; `moving` stays until the button is up, for its click to open nothing.
    pub fn cancel(&self) { self.held.set(vec![]); self.over.set(None); }
}

impl Ctx {
    /// The button pressed on the line `row` of the list.
    pub fn grab(self, row: usize, ev: &PointerEvent) {
        if ev.button() != 0 || ev.pointer_type() != "mouse" || self.source.with_untracked(|s| *s == Source::Drafts) { return; }
        self.drag.held.set(self.held_by(row));
        self.drag.from.set_value((f64::from(ev.client_x()), f64::from(ev.client_y())));
    }

    /// What dropping the mails held on this folder does; none when they can't go there.
    pub fn dropping(&self, account: &str, name: &str) -> Option<(Vec<MailId>, Action)> {
        self.folders.with(|f| dropped(f, f.iter().find(|f| f.account == account && f.name == name)?, &self.drag.held.get()))
    }

    /// Whether the folder is the one under the mails held.
    pub fn is_under(&self, account: &str, name: &str) -> bool { self.drag.over.with(|o| o.as_ref().is_some_and(|(a, n)| a == account && n == name)) }

    fn drag_to(self, ev: &PointerEvent) {
        let drag = self.drag;
        if drag.held.with_untracked(Vec::is_empty) { return; }
        // Released out of the window
        if ev.buttons() & 1 == 0 { drag.cancel(); drag.moving.set(false); return; }
        let (x, y) = (f64::from(ev.client_x()), f64::from(ev.client_y()));
        let (from_x, from_y) = drag.from.get_value();
        if !drag.moving.get_untracked() {
            if (x - from_x).hypot(y - from_y) < FAR { return; }
            drag.moving.set(true);
        }
        drag.at.set((x, y));
        let closest = |css: &str| ev.target()?.dyn_into::<Element>().ok()?.closest(css).ok()?;
        let over = closest("[data-folder]").and_then(|e| Some((e.get_attribute("data-account")?, e.get_attribute("data-folder")?))).filter(|(a, n)| untrack(|| self.dropping(a, n)).is_some());
        if drag.over.with_untracked(|o| *o != over) { drag.over.set(over); }
        if let Some(list) = closest(".entries") {
            let view = list.get_bounding_client_rect();
            let by = if y < view.top() + EDGE { -14 } else if y > view.bottom() - EDGE { 14 } else { 0 };
            if by != 0 { list.set_scroll_top(list.scroll_top() + by); }
        }
    }

    fn drop_held(self) {
        let drag = self.drag;
        let done = drag.over.get_untracked().and_then(|(a, n)| untrack(|| self.dropping(&a, &n)));
        drag.cancel();
        // The click that follows still sees it was a drag
        set_timeout(move || drag.moving.set(false), std::time::Duration::ZERO);
        if let Some((ids, action)) = done { self.act(ids, action); }
    }
}

pub fn listen(ctx: Ctx) {
    window_event_listener(leptos::ev::pointermove, move |ev| ctx.drag_to(&ev));
    // The web view would select the text the mouse goes over
    window_event_listener(leptos::ev::selectstart, move |ev| if !ctx.drag.held.with_untracked(Vec::is_empty) { ev.prevent_default(); });
    window_event_listener(leptos::ev::pointerup, move |_| ctx.drop_held());
    window_event_listener(leptos::ev::pointercancel, move |_| ctx.drop_held());
}

/// What is held, beside the pointer.
#[component]
pub fn Held() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let drag = ctx.drag;
    let what = move || drag.held.with(|h| match h.as_slice() { [one] => one.subject.clone(), h => ctx.with_values("mails_count", &[("count", &h.len().to_string())]) });
    let place = move || { let (x, y) = drag.at.get(); format!("transform: translate({}px, {}px)", x + 14.0, y + 10.0) };
    view! { <Show when=move || drag.moving.get() && !drag.held.with(Vec::is_empty)><div class="held" aria-hidden="true" style=place>{what}</div></Show> }
}
