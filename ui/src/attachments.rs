//! The attachments of the mail read: looked at, saved where the user wants,
//! shown in their folder.

use crate::api::ask;
use crate::icons::icon;
use crate::state::{Ctx, Focus};
use leptos::prelude::*;
use leptos::task::spawn_local;
use mince_core::keybindings::MailAction;
use mince_core::mail::{size_shown, Attachment, MailId};
use serde_json::json;

/// The attachment `index` of the mail `id` saved in the folder the user chooses, or all of them.
pub fn save(ctx: Ctx, id: MailId, index: Option<usize>) {
    ctx.run(async move {
        let Some(dir) = ask::<Option<String>>("choose_folder", json!({})).await? else { return Ok(()) };
        let paths: Vec<String> = ask("save_attachments", json!({ "id": id, "index": index, "dir": dir })).await?;
        // The folder is proposed for the next ones: other settings must not put the old one back
        ctx.setup.update(|s| s.settings.downloads = dir.clone());
        let shown = if let [one] = paths.as_slice() { one } else { &dir };
        ctx.succeed(ctx.with_values("saved_in", &[("path", shown)]));
        ctx.saved.update(|s| s.extend(paths.into_iter().enumerate().map(|(i, path)| ((id.clone(), index.unwrap_or(i)), path))));
        Ok(())
    });
}

/// The first attachment saved of the mail in use shown in its folder.
pub fn show_first(ctx: Ctx) {
    let Some(id) = ctx.current().map(|e| e.id) else { return };
    let path = ctx.saved.with_untracked(|s| s.iter().filter(|((of, _), _)| *of == id).min_by_key(|((_, i), _)| *i).map(|(_, p)| p.clone()));
    match path { Some(p) => show(ctx, p), None => ctx.fail_with("nothing_saved", "") }
}

fn show(ctx: Ctx, path: String) { ctx.run(ask("show_in_folder", json!({ "path": path }))); }

#[component]
pub fn Attachments() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    // Drawn again only for another mail, not when a star is put on it
    let all = Memo::new(move |_| ctx.opened.with(|o| o.as_ref().map(|o| (o.mail.envelope.id.clone(), o.mail.attachments.clone()))));
    view! {
        <nav class="entries" aria-label=move || ctx.t("frame_attachments") data-focus="attachments" on:focusin=move |_| ctx.focus.set(Focus::Attachments)>
            {move || all.get().map(|(id, all)| all.into_iter().map(|a| view! { <One id=id.clone() a/> }).collect_view())}
        </nav>
        <div class="buttons"><button title=move || ctx.shortcut("save_attachments") on:click=move |_| crate::actions::mail(ctx, MailAction::SaveAttachments)>{icon("save_attachments")}{move || ctx.t("action_save_attachments")}</button></div>
    }
}

/// An attachment: its name saves it, a button shows it in its folder once it is, its picture is below.
#[component]
fn One(id: MailId, a: Attachment) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let which = (id.clone(), a.index);
    let saved = move || ctx.saved.with(|s| s.get(&which).cloned());
    let label = move || ctx.t("action_show_in_folder");
    let picture = a.preview().map(|_| view! { <Picture id=id.clone() index=a.index name=a.name.clone()/> });
    view! {
        <div class="attachment">
            <button class="entry" title=move || ctx.t("save") on:click=move |_| save(ctx, id.clone(), Some(a.index))>{icon("attach")}<span>{a.name}</span><span class="date">{size_shown(a.size)}</span></button>
            {move || saved().map(|path| view! { <button class="tool in-folder" aria-label=label title=label on:click=move |_| show(ctx, path.clone())>{icon("show_in_folder")}</button> })}
            {picture}
        </div>
    }
}

/// The image, or the first page, once the program has drawn it.
#[component]
fn Picture(id: MailId, index: usize, name: String) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let drawn = RwSignal::new(None::<Option<String>>);
    // The mail may be left meanwhile
    spawn_local(async move { drawn.try_set(Some(ask("preview_attachment", json!({ "id": id, "index": index })).await.ok())); });
    move || drawn.try_get().flatten().map(|d| match d {
        Some(address) => view! { <img src=address alt=name.clone()/> }.into_any(),
        None => view! { <small>{ctx.t("no_preview")}</small> }.into_any(),
    })
}
