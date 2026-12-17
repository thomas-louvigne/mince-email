//! Mails dragged from the list to a folder, and tags to another. It is done with the pointer: the drag and
//! drop of the browser does not behave the same in every system's web view.

use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::drag::{Dropped, Holding};
use mince_core::wire::Source;
use wasm_bindgen::JsCast;
use web_sys::{Element, PointerEvent};

/// So many pixels make a drag of a click.
const FAR: f64 = 6.0;
/// So close to the edge of the folders, they scroll.
const EDGE: f64 = 28.0;

#[derive(Clone, Copy, Default)]
pub struct Drag {
    /// What the pointer holds.
    held: RwSignal<Option<Holding>>,
    from: StoredValue<(f64, f64)>,
    /// Away from where they were taken.
    pub moving: RwSignal<bool>,
    at: RwSignal<(f64, f64)>,
    /// The account and the name of the folder under it; no name: the account itself.
    over: RwSignal<Option<(String, String)>>,
}

impl Drag {
    /// Nothing held any more; `moving` stays until the button is up, for its click to open nothing.
    pub fn cancel(&self) { self.held.set(None); self.over.set(None); }
}

impl Ctx {
    /// The button pressed on the line `row` of the list.
    pub fn grab(self, row: usize, ev: &PointerEvent) {
        if self.source.with_untracked(|s| *s != Source::Drafts) { self.hold(Holding::Mails(self.held_by(row)), ev); }
    }

    /// The button pressed on a folder: only a tag is taken.
    pub fn grab_tag(self, account: &str, name: &str, ev: &PointerEvent) {
        let tag = self.folders.with_untracked(|all| all.iter().find(|f| f.account == account && f.name == name && f.tag().is_some()).cloned());
        if let Some(f) = tag { self.hold(Holding::Tag(f), ev); }
    }

    fn hold(self, what: Holding, ev: &PointerEvent) {
        if ev.button() != 0 || ev.pointer_type() != "mouse" { return; }
        self.drag.held.set(Some(what));
        self.drag.from.set_value((f64::from(ev.client_x()), f64::from(ev.client_y())));
    }

    /// What dropping what is held on this folder does; none when it can't go there.
    pub fn dropping(&self, account: &str, name: &str) -> Option<Dropped> {
        self.folders.with(|f| self.drag.held.with(|h| h.as_ref()?.on(f, account, name)))
    }

    /// Whether the folder is the one under what is held.
    pub fn is_under(&self, account: &str, name: &str) -> bool { self.drag.over.with(|o| o.as_ref().is_some_and(|(a, n)| a == account && n == name)) }

    fn drag_to(self, ev: &PointerEvent) {
        let drag = self.drag;
        if drag.held.with_untracked(Option::is_none) { return; }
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
        match done { Some(Dropped::Mails(ids, action)) => self.act(ids, action), Some(Dropped::Tag(f, into)) => self.move_folder(f, into), None => {} }
    }
}

pub fn listen(ctx: Ctx) {
    window_event_listener(leptos::ev::pointermove, move |ev| ctx.drag_to(&ev));
    // The web view would select the text the mouse goes over
    window_event_listener(leptos::ev::selectstart, move |ev| if ctx.drag.held.with_untracked(Option::is_some) { ev.prevent_default(); });
    window_event_listener(leptos::ev::pointerup, move |_| ctx.drop_held());
    window_event_listener(leptos::ev::pointercancel, move |_| ctx.drop_held());
}

/// What is held, beside the pointer.
#[component]
pub fn Held() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let drag = ctx.drag;
    let what = move || drag.held.with(|h| match h { None => String::new(), Some(Holding::Tag(f)) => ctx.name_alone(f), Some(Holding::Mails(m)) => match m.as_slice() { [one] => one.subject.clone(), m => ctx.with_values("mails_count", &[("count", &m.len().to_string())]) } });
    let place = move || { let (x, y) = drag.at.get(); format!("transform: translate({}px, {}px)", x + 14.0, y + 10.0) };
    view! { <Show when=move || drag.moving.get() && drag.held.with(Option::is_some)><div class="held" aria-hidden="true" style=place>{what}</div></Show> }
}
