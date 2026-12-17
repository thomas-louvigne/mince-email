//! The mail being written: its fields and its text, saved as a draft, sent.

use super::input::{self, Input};
use super::popup::{Ask, Popup};
use super::state::{App, Focus, Source};
use super::keys;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::compose::Draft;
use mince_core::editor::{Editor, Vi};
use mince_core::keybindings::{EditorAction, Keybindings};
use mince_core::{Format, Settings};

/// The fields over the text, by the key of their name.
pub const FIELDS: [&str; 4] = ["field_to", "field_cc", "field_bcc", "field_subject"];

pub struct Compose {
    pub draft: Draft,
    /// As it was opened or last saved.
    saved: Draft,
    file: Option<String>,
    pub fields: [Input; 4],
    /// The field with the cursor; `None` in the text.
    pub field: Option<usize>,
    pub editor: Editor,
    /// Lines of the text shown, to go a page down.
    pub height: usize,
}

impl Compose {
    pub fn new(draft: Draft, file: Option<String>, kb: &Keybindings, settings: &Settings) -> Self {
        let fields = [&draft.to, &draft.cc, &draft.bcc, &draft.subject].map(|f| Input::from(f.as_str()));
        let mut c = Self { field: draft.to.is_empty().then_some(0), editor: Editor::new(draft.format, &draft.body), fields, saved: draft.clone(), draft, file, height: 10 };
        c.follow(kb, settings);
        c
    }

    /// The editor set as the profile and the settings ask.
    pub fn follow(&mut self, kb: &Keybindings, settings: &Settings) {
        self.editor.prefs.emacs_mark = kb.base == "emacs";
        self.editor.prefs.numbers = settings.line_numbers;
        if kb.is_vi() != self.editor.vi.is_some() { self.editor.vi = kb.is_vi().then(Vi::default); }
    }

    /// The mail as it is written now.
    pub fn now(&self) -> Draft {
        let [to, cc, bcc, subject] = self.fields.each_ref().map(|f| f.value().to_string());
        Draft { to, cc, bcc, subject, body: self.editor.text(), ..self.draft.clone() }
    }

    /// Its text in the other format: what is written is not converted.
    fn switch_format(&mut self) {
        self.draft.format = match self.draft.format { Format::Org => Format::Markdown, Format::Markdown => Format::Org };
        let old = std::mem::replace(&mut self.editor, Editor::new(self.draft.format, ""));
        self.editor = Editor::new(self.draft.format, &old.text());
        (self.editor.cursor, self.editor.prefs, self.editor.vi) = (old.cursor, old.prefs, old.vi);
    }

    /// To the next part (the one before with `!forward`), from the text to the first field.
    fn step(&mut self, forward: bool) {
        let at = self.field.unwrap_or(FIELDS.len());
        let parts = FIELDS.len() + 1;
        let to = (at + if forward { 1 } else { parts - 1 }) % parts;
        self.field = (to < FIELDS.len()).then_some(to);
    }

    /// Vi's normal or visual mode has the keys of the text.
    pub fn commands(&self) -> bool { self.field.is_none() && self.editor.commands() }
}

impl App {
    pub fn compose(&mut self, draft: Draft, file: Option<String>) {
        // The one being written goes to the drafts
        if !self.save_draft() { return; }
        if self.in_settings() { self.go_tab(0); }
        self.writing_in = self.tabs.id();
        self.compose = Some(Compose::new(draft, file, &self.kb, &self.settings));
        self.focus = Focus::Compose;
        self.status = Default::default();
    }

    pub fn new_mail(&mut self) {
        let draft = self.engine.new_draft(&self.account());
        if let Some(d) = self.ok(draft) { self.compose(d, None); }
    }

    /// The mail being written saved, if it changed. False when it could not be.
    pub fn save_draft(&mut self) -> bool {
        let Some(c) = &self.compose else { return true };
        let now = c.now();
        if now == c.saved { return true; }
        let saved = self.engine.save_draft(c.file.as_deref(), &now);
        let Some(file) = self.ok(saved) else { return false };
        if let Some(c) = &mut self.compose { (c.file, c.saved) = (Some(file), now); }
        self.say("draft_saved");
        if self.source == Source::Drafts { self.reload(); }
        true
    }

    /// The mail being written closed: in the drafts if anything was written.
    pub fn close_compose(&mut self) {
        if !self.save_draft() { return; }
        self.compose = None;
        self.focus = if self.reading.is_some() { Focus::Reader } else { Focus::Mails };
    }

    /// The mail sent in the background. It is in the drafts until it has left.
    pub fn send(&mut self) {
        let Some(c) = &self.compose else { return };
        let draft = c.now();
        if let Err(p) = draft.check() { self.error(&p.into()); return; }
        if let Some(gone) = draft.attachments.iter().find(|a| !std::path::Path::new(a).is_file()) { self.error_text("attachment_missing", &gone.clone()); return; }
        let saved = self.engine.save_draft(c.file.as_deref(), &draft);
        let Some(file) = self.ok(saved) else { return };
        self.compose = None;
        self.focus = if self.reading.is_some() { Focus::Reader } else { Focus::Mails };
        self.say("sending");
        self.job({ let (file, draft) = (file.clone(), draft.clone()); move |e| e.send(Some(&file), &draft) }, move |app, r| match r {
            Ok(()) => { app.say("sent"); app.refresh(); }
            Err(e) => {
                if app.compose.is_none() { app.compose(draft, Some(file)); }
                app.error(&e);
            }
        });
    }

    pub fn attach(&mut self, path: &str) {
        let path = path.trim().trim_matches(['\'', '"']);
        let path = match (path.strip_prefix("~/"), std::env::home_dir()) { (Some(rest), Some(home)) => home.join(rest), _ => path.into() };
        if path.as_os_str().is_empty() { return; }
        // The whole path: the draft may be opened from another folder
        match path.canonicalize().ok().filter(|p| p.is_file()) {
            Some(p) => if let Some(c) = &mut self.compose { c.draft.attachments.push(p.display().to_string()); },
            None => self.error_text("attachment_missing", &path.display().to_string()),
        }
    }

    pub fn toggle_html(&mut self) { if let Some(c) = &mut self.compose { c.draft.html = !c.draft.html; } }

    pub fn toggle_format(&mut self) { if let Some(c) = &mut self.compose { c.switch_format(); } }

    /// To the next field; false when no mail is written.
    pub fn next_field(&mut self, forward: bool) -> bool { self.compose.as_mut().filter(|_| self.focus == Focus::Compose).map(|c| c.step(forward)).is_some() }

    // The keys

    /// A key that is no shortcut, in a field or the text.
    pub fn compose_key(&mut self, key: &KeyEvent) {
        let Some(c) = &mut self.compose else { return };
        if let Some(n) = c.field {
            match key.code {
                KeyCode::Enter | KeyCode::Down => c.step(true),
                KeyCode::Up if n > 0 => c.step(false),
                KeyCode::Tab => c.step(true),
                KeyCode::BackTab => c.step(false),
                KeyCode::Esc => c.field = None,
                _ => input::press(&mut c.fields[n], key),
            }
            return;
        }
        c.editor.plain_key(&keys::token(key).unwrap_or_default(), keys::typed(key), c.height);
    }

    /// A key of the text the editor waits for; false when it waits for none.
    pub fn editor_waits(&mut self, key: &KeyEvent) -> bool {
        let Some(c) = self.compose.as_mut().filter(|c| c.field.is_none()) else { return false };
        c.editor.waits(&keys::token(key).unwrap_or_default(), keys::typed(key), &self.kb, self.chord.pending())
    }

    /// An action of the editor. The key does its usual work when this does nothing.
    pub fn edit(&mut self, action: EditorAction, key: &KeyEvent) {
        let Some(c) = &mut self.compose else { return };
        if c.field.is_some() { return self.compose_key(key); }
        match action {
            EditorAction::Find => c.editor.find(true),
            EditorAction::FindPrevious => c.editor.find(false),
            EditorAction::InsertLink => {
                let (_, _, target, _) = c.editor.link_here();
                self.popup = Some(Popup::ask(self.t("action_insert_link"), Ask::Link, &target));
                return;
            }
            a => if !c.editor.action(a.id(), c.height) { return self.compose_key(key); },
        }
        self.after_edit();
    }

    /// What the editor says and copied.
    pub fn after_edit(&mut self) {
        let Some(c) = &mut self.compose else { return };
        if let Some(text) = c.editor.clipboard.take() { self.clipboard = Some(text); }
        if let Some(m) = c.editor.message.take() { self.status = (m, false); }
    }

    /// A link to `target` in place of the one under the cursor, or on the region.
    pub fn link(&mut self, target: &str) {
        let Some(c) = &mut self.compose else { return };
        let (a, b, _, text) = c.editor.link_here();
        if target.trim().is_empty() { return; }
        let link = match c.draft.format {
            Format::Org => mince_core::edit::format_link(target, &text),
            Format::Markdown => format!("[{}]({})", if text.is_empty() { target } else { &text }, target.trim()),
        };
        c.editor.put(a, b, &link);
    }

    pub fn paste(&mut self, text: &str) {
        match (&mut self.popup, &mut self.compose) {
            (Some(p), _) => p.paste(text),
            (None, Some(c)) if self.focus == Focus::Compose => match c.field {
                Some(n) => input::paste(&mut c.fields[n], text),
                None => c.editor.paste(&text.replace("\r\n", "\n").replace('\r', "\n")),
            },
            _ => {}
        }
    }
}
