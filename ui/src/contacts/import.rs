//! The contacts of a CSV file chosen: how many, and where they go, in the place of the card.

use crate::api::ask;
use crate::icons::icon;
use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::contact::{ImportFile, Imported};
use serde_json::json;

impl Ctx {
    /// The file chosen by the user, read.
    pub(super) fn choose_import(self) {
        if self.cards.data.with_untracked(|d| d.writable().is_empty()) { return self.fail_with("error_book_locked", ""); }
        self.run(async move {
            if let Some(file) = ask::<Option<ImportFile>>("choose_import", json!({})).await? { self.cards.form.set(None); self.cards.import.set(Some(file)); }
            Ok(())
        });
    }
}

#[component]
pub fn Import(file: ImportFile) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let books: Vec<_> = ctx.cards.data.with_untracked(|d| d.to_import().into_iter().map(|(b, n)| (b.clone(), n)).collect());
    let book = RwSignal::new(books.first().map(|(b, _)| b.url.clone()).unwrap_or_default());
    let busy = ctx.cards.importing;
    let (count, path) = (file.count.to_string(), StoredValue::new(file.path.clone()));
    let name = file.path.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
    let there = { let books = books.clone(); Memo::new(move |_| book.with(|url| books.iter().find(|(b, _)| b.url == *url).map_or(0, |(_, n)| *n))) };
    let go = move |replace: bool| {
        if busy.get_untracked() { return; }
        busy.set(true);
        ctx.say(ctx.t("import_starts"));
        let args = json!({ "path": path.get_value(), "book": book.get_untracked(), "replace": replace });
        ctx.run(async move {
            let done = ask::<Imported>("import_contacts", args).await;
            busy.set(false);
            let Imported { added, removed, backup } = done?;
            ctx.cards.import.set(None);
            ctx.load_contacts().await?;
            ctx.succeed(ctx.with_values(if backup.is_empty() { "import_done" } else { "import_replaced" }, &[("count", &added.to_string()), ("there", &removed.to_string()), ("path", &backup)]));
            Ok(())
        });
    };
    view! {
        <form class="import" on:submit=move |ev| ev.prevent_default()>
            <h2>{ctx.t("action_import_contacts")}</h2>
            <p>{format!("{} · {name}", ctx.with_values("import_found", &[("count", &count)]))}</p>
            {(file.without > 0).then(|| view! { <p class="help">{ctx.with_values("import_without", &[("count", &file.without.to_string())])}</p> })}
            {(books.len() > 1).then(|| view! { <label class="option"><span>{ctx.t("contact_book")}</span><select disabled=busy on:change=move |ev| book.set(event_target_value(&ev))>{books.into_iter().map(|(b, n)| view! { <option value=b.url>{format!("{} ({n})", b.name)}</option> }).collect_view()}</select></label> })}
            <div class="toolbar">
                <button type="button" class="main" disabled=busy on:click=move |_| go(false)>{icon("add")}{ctx.t("import_add")}</button>
                <Show when=move || there.get() != 0><button type="button" class="danger" disabled=busy on:click=move |_| go(true)>{move || ctx.with_values("import_replace", &[("there", &there.get().to_string())])}</button></Show>
                <button type="button" disabled=busy on:click=move |_| { ctx.leave_contact(); }>{ctx.t("cancel")}</button>
            </div>
            <Show when=move || there.get() != 0><p class="help">{ctx.t("import_help")}</p></Show>
        </form>
    }
}
