//! A field of recipients, the contacts proposed under it as one types.

use crate::compose::tab_on;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::compose::Draft;
use mince_core::contact::suggest::{completed, is_chosen, suggestions};

#[component]
pub fn Recipients(key: &'static str, read: fn(&Draft) -> &str, write: fn(&mut Draft, String)) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let value = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().map(|w| read(&w.draft).to_string()).unwrap_or_default()));
    let put = move |v: String| ctx.writing.update(|w| if let Some(w) = w { write(&mut w.draft, v); });
    let (names, at) = (RwSignal::new(Vec::<String>::new()), RwSignal::new(None::<usize>));
    let take = move |i: usize| if let Some(name) = names.with_untracked(|n| n.get(i).cloned()) { put(completed(&value.get_untracked(), &name)); names.set(vec![]); };
    let typed = move |v: String| {
        names.set(ctx.cards.proposed(|all| suggestions(all, &v)));
        at.set(is_chosen(&v).then_some(0));
        put(v);
    };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        let count = names.with_untracked(Vec::len);
        if ev.is_composing() || ev.ctrl_key() || ev.alt_key() || ev.meta_key() || ev.shift_key() { return; }
        // The one chosen is taken, and that is all for this field
        if ev.key() == "Tab" { if count > 0 && let Some(i) = at.get_untracked() { take(i); } return tab_on(&ev); }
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
    let list = format!("{key}-names");
    let (owned, line) = (list.clone(), move |i: usize| format!("{key}-name-{i}"));
    let shown = move || names.with(|n| !n.is_empty());
    view! {
        <div class="with-names">
            <label class="field"><span>{move || ctx.t(key)}</span>
                <input type="text" spellcheck="false" autocomplete="off" role="combobox" aria-autocomplete="list" aria-controls=owned aria-expanded=move || shown().to_string()
                    aria-activedescendant=move || at.get().filter(|_| shown()).map(line)
                    prop:value=move || value.get() on:input=move |ev| typed(event_target_value(&ev)) on:keydown=on_key on:blur=move |_| names.set(vec![])/>
            </label>
            <ul class="names" id=list role="listbox" aria-label=move || ctx.t("action_open_contacts") hidden=move || !shown()>
                // The field keeps the keyboard
                {move || names.get().into_iter().enumerate().map(|(i, name)| view! {
                    <li id=line(i) role="option" aria-selected=move || (at.get() == Some(i)).to_string() on:mousedown=move |ev| { ev.prevent_default(); take(i); }>{name}</li>
                }).collect_view()}
            </ul>
        </div>
    }
}
