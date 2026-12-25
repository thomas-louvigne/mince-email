//! A field with what can be put in it proposed under it as one types.

use crate::state::Ctx;
use leptos::prelude::*;
use std::sync::Arc;

/// What fits a text.
type Find = Arc<dyn Fn(&str) -> Vec<String> + Send + Sync>;

/// What fits a field, and what is done with the one taken.
#[derive(Clone)]
pub struct Proposals {
    /// Those that fit the text of the field.
    pub find: Find,
    /// The field with the one taken.
    pub completed: fn(&str, &str) -> String,
    /// Whether the first one is chosen without asking.
    pub is_chosen: fn(&str) -> bool,
    /// Proposed before anything is typed.
    pub at_once: bool,
}

/// `line`: the class of the line of the field; `tab`: what Tab does beyond taking the one chosen.
#[component]
pub fn Proposed(key: &'static str, line: &'static str, list: &'static str, #[prop(into)] value: Signal<String>, put: Callback<String>, with: Proposals, tab: fn(&web_sys::KeyboardEvent)) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (names, at) = (RwSignal::new(Vec::<String>::new()), RwSignal::new(None::<usize>));
    let Proposals { find, completed, is_chosen, at_once } = with;
    let take = move |i: usize| if let Some(name) = names.with_untracked(|n| n.get(i).cloned()) { put.run(completed(&value.get_untracked(), &name)); names.set(vec![]); };
    let propose = move |v: &str| {
        names.set(find(v));
        at.set(is_chosen(v).then_some(0));
    };
    let first = propose.clone();
    let typed = move |v: String| { propose(&v); put.run(v); };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        let count = names.with_untracked(Vec::len);
        if ev.is_composing() || ev.ctrl_key() || ev.alt_key() || ev.meta_key() || ev.shift_key() { return; }
        // The one chosen is taken, and that is all for this field
        if ev.key() == "Tab" { if count > 0 && let Some(i) = at.get_untracked() { take(i); } return tab(&ev); }
        if count == 0 { return; }
        match (ev.key().as_str(), at.get_untracked()) {
            ("ArrowDown", i) => at.set(Some(i.map_or(0, |i| (i + 1) % count))),
            ("ArrowUp", i) => at.set(Some(i.map_or(count - 1, |i| (i + count - 1) % count))),
            ("Enter", Some(i)) => take(i),
            ("Escape", _) => names.set(vec![]),
            _ => return,
        }
        ev.prevent_default();
    };
    let id = format!("{key}-names");
    let (owned, of) = (id.clone(), move |i: usize| format!("{key}-name-{i}"));
    let shown = move || names.with(|n| !n.is_empty());
    view! {
        <div class="with-names">
            <label class=line><span>{move || ctx.t(key)}</span>
                <input type="text" spellcheck="false" autocomplete="off" role="combobox" aria-autocomplete="list" aria-controls=owned aria-expanded=move || shown().to_string()
                    aria-activedescendant=move || at.get().filter(|_| shown()).map(of)
                    prop:value=move || value.get() on:input=move |ev| typed(event_target_value(&ev)) on:keydown=on_key on:blur=move |_| names.set(vec![])
                    on:focus=move |_| if at_once { value.with_untracked(|v| first(v)); }/>
            </label>
            <ul class="names" id=id role="listbox" aria-label=move || ctx.t(list) hidden=move || !shown()>
                // The field keeps the keyboard
                {move || names.get().into_iter().enumerate().map(|(i, name)| view! {
                    <li id=of(i) role="option" aria-selected=move || (at.get() == Some(i)).to_string() on:mousedown=move |ev| { ev.prevent_default(); take(i); }>{name}</li>
                }).collect_view()}
            </ul>
        </div>
    }
}
