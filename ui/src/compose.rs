//! The mail being written: its fields, its text, its attachments.

use crate::api::ask;
use crate::editor::{self, EditorView};
use crate::icons::icon;
use crate::state::{Answer, Ctx, Focus, Writing};
use leptos::prelude::*;
use mince_core::compose::Draft;
use mince_core::editor::Editor;
use mince_core::images::is_image;
use mince_core::keybindings::{ComposeAction, EditorAction, Place};
use mince_core::wire::Source;
use mince_core::Format;
use serde_json::json;

impl Ctx {
    pub fn new_mail(self) {
        let account = self.account();
        self.run(async move { let draft = ask("new_draft", json!({ "account": account })).await?; self.compose(draft, None).await });
    }

    /// `draft` written; the one that was goes to the drafts.
    pub async fn compose(self, draft: Draft, file: Option<String>) -> Answer<()> {
        self.save_draft().await?;
        if untrack(|| self.in_settings() || self.in_contacts()) { self.go_tab(0); }
        self.writing_in.set(self.tabs.with_untracked(|t| t.id()));
        let mut e = Editor::new(draft.format, &draft.body);
        self.setup.with_untracked(|s| editor::follow(&mut e, s));
        self.editor.set(Some(e));
        let first = if draft.to.is_empty() { ".compose input" } else { ".edit-layer" };
        self.writing.set(Some(Writing { saved: draft.clone(), draft, file, copies: false }));
        self.focus.set(Focus::Compose);
        self.status.set(Default::default());
        focus_soon(first);
        Ok(())
    }

    /// The mail as it is written now.
    fn now(&self) -> Option<Writing> {
        let mut w = self.writing.get_untracked()?;
        self.editor.with_untracked(|e| if let Some(e) = e { w.draft.body = e.text(); });
        Some(w)
    }

    /// The mail saved, if it changed: whether it did.
    pub async fn save_draft(self) -> Answer<bool> {
        let Some(w) = self.now().filter(|w| w.draft != w.saved) else { return Ok(false) };
        let file: String = ask("save_draft", json!({ "file": w.file, "draft": w.draft })).await?;
        self.writing.update_untracked(|now| if let Some(now) = now { (now.file, now.saved) = (Some(file), w.draft); });
        if self.source.get_untracked() == Source::Drafts { self.reload().await?; }
        Ok(true)
    }

    fn leave_compose(self) {
        self.writing.set(None);
        self.editor.set(None);
        self.focus.set(if self.opened.with_untracked(Option::is_some) { Focus::Reader } else { Focus::Mails });
    }

    /// The mail closed: in the drafts if anything was written.
    pub async fn close_compose(self) -> Answer<()> {
        self.save_draft().await?;
        if self.writing.with_untracked(|w| w.as_ref().is_some_and(|w| w.file.is_some())) { self.say(self.t("draft_saved")); }
        self.leave_compose();
        Ok(())
    }

    pub async fn quit(self) -> Answer<()> {
        self.save_draft().await?;
        ask("quit", json!({})).await
    }

    /// The mail sent. It is in the drafts until it has left, and comes back if it can't.
    pub async fn send(self) -> Answer<()> {
        let Some(w) = self.now() else { return Ok(()) };
        if let Err(p) = w.draft.check() {
            use mince_core::compose::Problem::*;
            match p { NoRecipient => self.fail_with("error_no_recipient", ""), BadAddress(a) => self.fail_with("error_bad_address", &a) }
            return Ok(());
        }
        let file: String = ask("save_draft", json!({ "file": w.file, "draft": w.draft })).await?;
        self.leave_compose();
        match self.setup.with_untracked(|s| s.settings.undo_send_seconds) { 0 => self.say(self.t("sending")), n => self.say_undoable(self.with_values("sending_soon", &[("count", &n.to_string())]), n) }
        match ask::<bool>("send", json!({ "file": file, "draft": w.draft })).await {
            Ok(true) => { self.say(self.t("sent")); self.refresh().await }
            // Taken back, or refused: it is written again
            r => {
                if self.writing.with_untracked(Option::is_none) { self.compose(w.draft, Some(file)).await?; }
                r?;
                self.say(self.t("send_undone"));
                Ok(())
            }
        }
    }

    pub async fn attach(self) -> Answer<()> {
        let files: Vec<String> = ask("attach", json!({})).await?;
        self.writing.update(|w| if let Some(w) = w { w.draft.attachments.extend(files); });
        Ok(())
    }

    /// Images chosen, shown in the text where the cursor is and sent with it.
    pub async fn insert_image(self) -> Answer<()> {
        for path in ask::<Vec<String>>("attach", json!({})).await? {
            if !is_image(&path) { self.fail_with("error_not_image", &path); continue; }
            self.editor.update(|e| if let Some(e) = e { e.put_image(&path); });
            self.writing.update(|w| if let Some(w) = w && !w.draft.attachments.contains(&path) { w.draft.attachments.push(path); });
        }
        focus_soon(".edit-layer");
        Ok(())
    }

    /// A file no longer joined, nor shown in the text.
    fn detach(self, i: usize) {
        let Some(path) = self.writing.try_update(|w| w.as_mut().map(|w| w.draft.attachments.remove(i))).flatten() else { return };
        self.editor.update(|e| if let Some(e) = e { e.drop_image(&path); });
    }

    pub fn show_copies(self) {
        self.writing.update(|w| if let Some(w) = w { w.copies = true; });
        focus_soon(".copies input");
    }

    /// The mail sent from the next account.
    pub fn next_sender(self) {
        let accounts = self.setup.with_untracked(|s| s.accounts.clone());
        self.writing.update(|w| if let Some(w) = w {
            let at = accounts.iter().position(|a| a.name == w.draft.account).map_or(0, |i| i + 1);
            if let Some(next) = accounts.into_iter().cycle().nth(at) { w.draft.account = next.name; }
        });
    }

    /// The text in the other format: what is written is not converted.
    pub fn switch_format(self) {
        let Some(w) = self.now() else { return };
        let format = match w.draft.format { Format::Org => Format::Markdown, Format::Markdown => Format::Org };
        let mut e = Editor::new(format, &w.draft.body);
        self.setup.with_untracked(|s| editor::follow(&mut e, s));
        self.editor.set(Some(e));
        self.writing.update(|w| if let Some(w) = w { w.draft.format = format; });
    }
}

/// The keyboard given to what matches `css`, once it is drawn.
pub fn focus_soon(css: &'static str) {
    request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        let found = document().query_selector(css).ok().flatten().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(e) = found { let _ = e.focus(); }
    });
}

#[component]
pub fn Compose() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let draft = move |read: fn(&Draft) -> String| ctx.writing.with(|w| w.as_ref().map(|w| read(&w.draft)).unwrap_or_default());
    let change = move |f: &dyn Fn(&mut Draft)| ctx.writing.update(|w| if let Some(w) = w { f(&mut w.draft); });
    let field = move |key: &'static str, read: fn(&Draft) -> String, write: fn(&mut Draft, String)| view! {
        <label class="field"><span>{move || ctx.t(key)}</span>
            <input type="text" spellcheck="false" prop:value=move || draft(read) on:input=move |ev| { let v = event_target_value(&ev); change(&|d| write(d, v.clone())); }/>
        </label>
    };
    let button = move |action: ComposeAction, class: &'static str| view! {
        <button class=class title=move || ctx.shortcut(action.id()) on:click=move |_| crate::actions::compose(ctx, action)>{icon(action.id())}{move || ctx.t(&format!("action_{}", action.id()))}</button>
    };
    // The text keeps the keyboard and its selection
    let format_button = move |place: Place, id: &'static str| {
        let name = move || ctx.t(&format!("action_{id}"));
        let act = move |_| { crate::actions::run(ctx, place, id, ""); if ctx.popup.with_untracked(Option::is_none) { focus_soon(".edit-layer"); } };
        view! { <button class="tool" aria-label=name title=move || format!("{} ({})", name(), ctx.shortcut(id)) on:mousedown=|ev| ev.prevent_default() on:click=act>{icon(id)}</button> }
    };
    let copies = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().is_some_and(|w| w.copies || !w.draft.cc.is_empty() || !w.draft.bcc.is_empty())));
    let html = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().is_some_and(|w| w.draft.html)));
    let format = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().map(|w| w.draft.format).unwrap_or_default()));
    let attachments = move || ctx.writing.with(|w| w.as_ref().map(|w| w.draft.attachments.clone()).unwrap_or_default()).into_iter().enumerate().map(|(i, path)| {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_string();
        let label = format!("{} {name}", ctx.t("remove"));
        view! { <li title=path>{name}<button class="tool" aria-label=label on:click=move |_| ctx.detach(i)>{icon("close")}</button></li> }
    }).collect_view();
    view! {
        <section class="compose" on:focusin=move |_| ctx.focus.set(Focus::Compose)>
            <div class="toolbar">
                {button(ComposeAction::Send, "main")}
                {button(ComposeAction::Attach, "")}
                <div class="choice" role="group">
                    <button aria-pressed=move || html.get().to_string() title=move || ctx.shortcut("toggle_html") on:click=move |_| change(&|d| d.html = true)>{move || ctx.t("as_html")}</button>
                    <button aria-pressed=move || (!html.get()).to_string() title=move || ctx.shortcut("toggle_html") on:click=move |_| change(&|d| d.html = false)>{move || ctx.t("as_text")}</button>
                </div>
                <div class="choice" role="group">
                    {Format::ALL.into_iter().map(|f| view! {
                        <button aria-pressed=move || (format.get() == f).to_string() title=move || ctx.shortcut("toggle_format") on:click=move |_| if format.get_untracked() != f { ctx.switch_format(); }>{f.id()}</button>
                    }).collect_view()}
                </div>
                <button class="tool end" aria-label=move || ctx.t("action_close") title=move || format!("{} ({})", ctx.t("action_close"), ctx.shortcut("close")) on:click=move |_| ctx.run(ctx.close_compose())>{icon("close")}</button>
            </div>
            <Show when=move || ctx.setup.with(|s| s.accounts.len() > 1)>
                <label class="field"><span>{move || ctx.t("field_from")}</span>
                    <select on:change=move |ev| { let v = event_target_value(&ev); change(&|d| d.account = v.clone()); }>
                        {move || ctx.setup.with(|s| s.accounts.clone()).into_iter().map(|a| { let name = a.name.clone(); view! { <option value=a.name selected=move || draft(|d| d.account.clone()) == name>{a.email}</option> } }).collect_view()}
                    </select>
                </label>
            </Show>
            <div class="recipients">
                {field("field_to", |d| d.to.clone(), |d, v| d.to = v)}
                <Show when=move || !copies.get()>
                    <button class="quiet" aria-label=move || ctx.t("action_show_copies") title=move || format!("{} ({})", ctx.t("action_show_copies"), ctx.shortcut("show_copies")) on:click=move |_| ctx.show_copies()>{move || format!("{} {}", ctx.t("field_cc"), ctx.t("field_bcc"))}</button>
                </Show>
            </div>
            <Show when=move || copies.get()>
                <div class="copies">
                    {field("field_cc", |d| d.cc.clone(), |d, v| d.cc = v)}
                    {field("field_bcc", |d| d.bcc.clone(), |d, v| d.bcc = v)}
                </div>
            </Show>
            {field("field_subject", |d| d.subject.clone(), |d, v| d.subject = v)}
            <div class="formatting" role="toolbar" aria-label=move || ctx.t("formatting")>
                {[EditorAction::Bold, EditorAction::Italic, EditorAction::Underline, EditorAction::Strikethrough, EditorAction::BulletList, EditorAction::Quote, EditorAction::InsertLink].map(|a| format_button(Place::Editor, a.id())).collect_view()}
                {format_button(Place::Compose, ComposeAction::InsertImage.id())}
            </div>
            <ul class="attached">{attachments}</ul>
            <EditorView/>
        </section>
    }
}
