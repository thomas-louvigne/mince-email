//! The mail being written: its fields, its text, its attachments.

use crate::recipients::Recipients;
use crate::api::ask;
use crate::editor::{self, EditorView};
use crate::icons::icon;
use crate::popup::{Command, Popup};
use crate::state::{Answer, Ctx, Focus, Status, Writing};
use leptos::prelude::*;
use mince_core::compose::Draft;
use mince_core::editor::Editor;
use mince_core::images::is_image;
use mince_core::keybindings::{ComposeAction, EditorAction, Place};
use mince_core::tabs::Kind;
use mince_core::signature;
use mince_core::wire::{ConfigFile, Source};
use mince_core::Format;
use serde_json::json;

impl Ctx {
    pub fn new_mail(self) {
        let account = self.account();
        self.run(async move { let draft = ask("new_draft", json!({ "account": account })).await?; self.compose(draft, None).await });
    }

    /// `draft` written; the one that was goes to the drafts.
    pub async fn compose(self, draft: Draft, file: Option<String>) -> Answer<()> {
        self.put_away().await?;
        if untrack(|| self.in_settings() || self.in_contacts()) { self.go_tab(0); }
        self.writing_in.set(self.tabs.with_untracked(|t| t.id()));
        let mut e = Editor::new(draft.format, &draft.body);
        self.setup.with_untracked(|s| editor::follow(&mut e, s));
        self.editor.set(Some(e));
        let first = first_field(&draft);
        self.writing.set(Some(Writing { saved: draft.clone(), draft, file, config: None, copies: false }));
        self.focus.set(Focus::Compose);
        self.status.set(Default::default());
        focus_soon(first);
        Ok(())
    }

    /// Whether what is written is a file of the configuration.
    pub fn editing_file(&self) -> bool { self.writing.with_untracked(|w| w.as_ref().is_some_and(|w| w.config.is_some())) }

    /// The file `which` of the configuration in a tab, in place of what was written.
    pub async fn edit_file(self, which: ConfigFile) -> Answer<()> {
        if self.writing.with_untracked(Option::is_some) { self.close_compose().await?; }
        let (name, text): (String, String) = ask("edit_file", json!({ "which": which })).await?;
        // A profile or a theme of the user's may have been made for it
        self.load_setup().await?;
        // A theme is CSS, the phrases are text: near enough to Markdown
        let mut e = Editor::new(Format::Markdown, &text);
        self.setup.with_untracked(|s| editor::follow(&mut e, s));
        e.prefs.yaml = which.is_yaml();
        let at = self.tabs.try_update(|t| t.add(Kind::File(name.clone()), None)).unwrap_or(0);
        self.writing_in.set(self.tabs.with_untracked(|t| t.id_at(at)).unwrap_or_default());
        self.editor.set(Some(e));
        let draft = Draft { subject: name, body: text, format: Format::Markdown, ..Draft::default() };
        self.writing.set(Some(Writing { saved: draft.clone(), draft, file: None, config: Some(which), copies: false }));
        self.go_tab(at);
        Ok(())
    }

    /// What is written saved: a mail in the drafts; a file is closed too.
    async fn put_away(self) -> Answer<()> { if self.editing_file() { self.close_compose().await } else { self.save_draft().await.map(|_| ()) } }

    /// The mail as it is written now.
    fn now(&self) -> Option<Writing> {
        let mut w = self.writing.get_untracked()?;
        self.editor.with_untracked(|e| if let Some(e) = e { w.draft.body = e.text(); });
        Some(w)
    }

    /// The mail saved, if it changed: whether it did.
    pub async fn save_draft(self) -> Answer<bool> {
        let Some(w) = self.now().filter(|w| w.draft != w.saved) else { return Ok(false) };
        if let Some(which) = w.config {
            ask::<()>("save_file", json!({ "which": which, "was": w.saved.body, "text": w.draft.body })).await?;
            let name = w.draft.subject.clone();
            self.writing.update_untracked(|now| if let Some(now) = now { now.saved = w.draft; });
            self.load_setup().await?;
            self.forget_accounts();
            self.refresh().await?;
            self.say(self.with_values("file_saved", &[("path", &name)]));
            return Ok(true);
        }
        let file: String = ask("save_draft", json!({ "file": w.file, "draft": w.draft })).await?;
        self.writing.update_untracked(|now| if let Some(now) = now { (now.file, now.saved) = (Some(file), w.draft); });
        if self.source.get_untracked() == Source::Drafts { self.reload().await?; }
        Ok(true)
    }

    /// What is written left as it is saved; a file goes with its tab.
    pub fn leave_compose(self) {
        let file = self.editing_file().then(|| self.writing_in.get_untracked());
        self.writing.set(None);
        self.editor.set(None);
        self.focus.set(if self.opened.with_untracked(Option::is_some) { Focus::Reader } else { Focus::Mails });
        if let Some(at) = file.and_then(|id| self.tabs.with_untracked(|t| (0..t.kinds().count()).find(|&i| t.id_at(i) == Some(id)))) { self.drop_tab(at); }
    }

    /// The mail closed: in the drafts if anything was written.
    pub async fn close_compose(self) -> Answer<()> {
        if let Err(e) = self.save_draft().await {
            // A mail is kept open; a file that can't be read may be given up
            if self.editing_file() { self.popup.set(Some(Popup::Confirm(self.with_values("file_drop", &[("detail", &self.with_values(&e.key, &[("detail", &e.detail)]))]), Command::DropFile))); }
            return Err(e);
        }
        if self.writing.with_untracked(|w| w.as_ref().is_some_and(|w| w.file.is_some())) { self.say(self.t("draft_saved")); }
        self.leave_compose();
        Ok(())
    }

    pub async fn quit(self) -> Answer<()> {
        self.put_away().await?;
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
        match self.setup.with_untracked(|s| s.settings.undo_send_seconds) { 0 => self.say(self.t("sending")), n => self.status.set(Status { undo: Some(n), leaves: true, ..Status::default() }) }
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
    request_animation_frame(move || focus_now(css));
}

/// Where a mail is begun.
pub fn first_field(draft: &Draft) -> &'static str { if draft.to.is_empty() { ".compose input" } else { ".edit-layer" } }

pub fn focus_now(css: &str) {
    use wasm_bindgen::JsCast;
    let found = document().query_selector(css).ok().flatten().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(e) = found { let _ = e.focus(); }
}

/// Tab in a field: to the next one, then to the text, past the buttons between them.
pub fn tab_on(ev: &web_sys::KeyboardEvent) {
    use wasm_bindgen::JsCast;
    if ev.default_prevented() || ev.key() != "Tab" || ev.shift_key() || ev.ctrl_key() || ev.alt_key() || ev.meta_key() { return; }
    let Ok(fields) = document().query_selector_all(".compose .field input, .edit-layer") else { return };
    let all: Vec<web_sys::HtmlElement> = (0..fields.length()).filter_map(|i| fields.item(i)?.dyn_into().ok()).collect();
    let here = document().active_element();
    let Some(next) = all.iter().position(|f| here.as_ref().is_some_and(|h| h == f.unchecked_ref::<web_sys::Element>())).and_then(|i| all.get(i + 1)) else { return };
    ev.prevent_default();
    let _ = next.focus();
}

#[component]
pub fn Compose() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let file = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().is_some_and(|w| w.config.is_some())));
    view! {
        <section class="compose" on:focusin=move |_| ctx.focus.set(Focus::Compose)>
            <Show when=move || file.get() fallback=|| view! { <MailHead/> }>
                <div class="toolbar">
                    <button class="main" title=move || ctx.shortcut("save_draft") on:click=move |_| crate::actions::compose(ctx, ComposeAction::SaveDraft)>{icon("check")}{move || ctx.t("save")}</button>
                    {close_button(ctx)}
                </div>
            </Show>
            <EditorView/>
        </section>
    }
}

fn close_button(ctx: Ctx) -> impl IntoView {
    view! { <button class="tool end" aria-label=move || ctx.t("action_close") title=move || format!("{} ({})", ctx.t("action_close"), ctx.shortcut("close")) on:click=move |_| ctx.run(ctx.close_compose())>{icon("close")}</button> }
}

/// What is over the text of a mail: what is done with it, its fields, its attachments.
#[component]
fn MailHead() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let draft = move |read: fn(&Draft) -> String| ctx.writing.with(|w| w.as_ref().map(|w| read(&w.draft)).unwrap_or_default());
    let change = move |f: &dyn Fn(&mut Draft)| ctx.writing.update(|w| if let Some(w) = w { f(&mut w.draft); });
    let field = move |key: &'static str, read: fn(&Draft) -> String, write: fn(&mut Draft, String)| view! {
        <label class="field"><span>{move || ctx.t(key)}</span>
            <input type="text" spellcheck="false" prop:value=move || draft(read) on:input=move |ev| { let v = event_target_value(&ev); change(&|d| write(d, v.clone())); } on:keydown=move |ev| tab_on(&ev)/>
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
                {close_button(ctx)}
            </div>
            <Show when=move || ctx.setup.with(|s| s.accounts.len() > 1)>
                <label class="field"><span>{move || ctx.t("field_from")}</span>
                    <select on:change=move |ev| { let v = event_target_value(&ev); change(&|d| d.account = v.clone()); }>
                        {move || ctx.setup.with(|s| s.accounts.clone()).into_iter().map(|a| { let name = a.name.clone(); view! { <option value=a.name selected=move || draft(|d| d.account.clone()) == name>{a.email}</option> } }).collect_view()}
                    </select>
                </label>
            </Show>
            <div class="recipients">
                <Recipients key="field_to" read=|d| &d.to write=|d, v| d.to = v/>
                <Show when=move || !copies.get()>
                    <button class="quiet" aria-label=move || ctx.t("action_show_copies") title=move || format!("{} ({})", ctx.t("action_show_copies"), ctx.shortcut("show_copies")) on:click=move |_| ctx.show_copies()>{move || format!("{} {}", ctx.t("field_cc"), ctx.t("field_bcc"))}</button>
                </Show>
            </div>
            <Show when=move || copies.get()>
                <div class="copies">
                    <Recipients key="field_cc" read=|d| &d.cc write=|d, v| d.cc = v/>
                    <Recipients key="field_bcc" read=|d| &d.bcc write=|d, v| d.bcc = v/>
                </div>
            </Show>
            {field("field_subject", |d| d.subject.clone(), |d, v| d.subject = v)}
            <div class="formatting" role="toolbar" aria-label=move || ctx.t("formatting")>
                {[EditorAction::Bold, EditorAction::Italic, EditorAction::Underline, EditorAction::Strikethrough, EditorAction::BulletList, EditorAction::Quote, EditorAction::InsertLink].map(|a| format_button(Place::Editor, a.id())).collect_view()}
                {format_button(Place::Compose, ComposeAction::InsertImage.id())}
                <SignatureChoice/>
            </div>
            <ul class="attached">{attachments}</ul>
    }
}

/// The signature of the mail, or none.
#[component]
fn SignatureChoice() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let all = Memo::new(move |_| ctx.setup.with(|s| s.signatures.clone()));
    let here = Memo::new(move |_| ctx.editor.with(|e| e.as_ref().and_then(|e| all.with(|all| signature::current(&e.text(), all).map(|s| s.file.clone())))).unwrap_or_default());
    let sign = move |file: String| {
        all.with_untracked(|all| editor::change(ctx, |e| signature::change(e, all, all.iter().find(|s| s.file == file).map(|s| s.text.as_str()))));
        focus_soon(".edit-layer");
    };
    let option = move |file: String, label: String| { let value = file.clone(); view! { <option value=value prop:selected=move || here.with(|h| *h == file)>{label}</option> } };
    view! {
        <Show when=move || all.with(|a| !a.is_empty())>
            <select class="signature" aria-label=move || ctx.t("signature") title=move || format!("{} ({})", ctx.t("action_choose_signature"), ctx.shortcut("choose_signature")) on:change=move |ev| sign(event_target_value(&ev))>
                {move || option(String::new(), ctx.t("signature_none"))}
                {move || all.get().into_iter().map(|s| option(s.file.clone(), s.label().to_string())).collect_view()}
            </select>
        </Show>
    }
}
