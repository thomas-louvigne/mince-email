//! A field of recipients, the contacts proposed under it as one types.

use crate::compose::tab_on;
use crate::proposed::{Proposals, Proposed};
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::compose::Draft;
use mince_core::contact::suggest::{completed, is_chosen, suggestions};
use std::sync::Arc;

#[component]
pub fn Recipients(key: &'static str, read: fn(&Draft) -> &str, write: fn(&mut Draft, String)) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let value = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().map(|w| read(&w.draft).to_string()).unwrap_or_default()));
    let put = Callback::new(move |v: String| ctx.writing.update(|w| if let Some(w) = w { write(&mut w.draft, v); }));
    let with = Proposals { find: Arc::new(move |v| ctx.cards.proposed(|all| suggestions(all, v))), completed, is_chosen, at_once: false };
    view! { <Proposed key=key line="field" list="action_open_contacts" value=value put=put with=with tab=tab_on/> }
}
