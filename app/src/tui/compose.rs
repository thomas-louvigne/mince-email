//! The mail being written: its fields and its text, saved as a draft, sent.

use super::input::{self, Input};
use super::popup::{Ask, Command, Popup};
use super::state::{App, Focus, Source};
use super::keys;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::compose::Draft;
use mince_core::editor::{Editor, Vi};
use mince_core::i18n::Texts;
use mince_core::images::is_image;
use mince_core::keybindings::{EditorAction, Keybindings, Place};
use mince_core::tabs::Kind;
use mince_core::wire::ConfigFile;
use mince_core::{Format, Settings};
use std::time::{Duration, Instant};

/// The fields over the text, by the key of their name.
pub const FIELDS: [&str; 4] = ["field_to", "field_cc", "field_bcc", "field_subject"];

/// What the bar over the text does, by the table of the action and its id.
pub const BAR: [(&str, Place, &str); 8] = [("B", Place::Editor, "bold"), ("I", Place::Editor, "italic"), ("U", Place::Editor, "underline"), ("S", Place::Editor, "strikethrough"),
    ("•", Place::Editor, "bullet_list"), (">", Place::Editor, "quote"), ("@", Place::Editor, "insert_link"), ("▣", Place::Compose, "insert_image")];

pub struct Compose {
    pub draft: Draft,
    /// As it was opened or last saved.
    saved: Draft,
    file: Option<String>,
    /// Not a mail but this file of the configuration: its name is the subject, its text the body.
    pub config: Option<ConfigFile>,
    /// The contacts proposed.
    pub names: super::names::Names,
    pub fields: [Input; 4],
    /// The fields of the copies are shown.
    copies: bool,
    /// The field with the cursor; `None` in the text.
    pub field: Option<usize>,
    pub editor: Editor,
    /// Lines of the text shown, to go a page down.
    pub height: usize,
    /// The images it shows.
    pub pictures: super::pictures::Pictures,
}

impl Compose {
    pub fn new(draft: Draft, file: Option<String>, kb: &Keybindings, settings: &Settings) -> Self {
        let fields = [&draft.to, &draft.cc, &draft.bcc, &draft.subject].map(|f| Input::from(f.as_str()));
        let copies = !draft.cc.is_empty() || !draft.bcc.is_empty();
        let mut c = Self { copies, field: draft.to.is_empty().then_some(0), editor: Editor::new(draft.format, &draft.body), fields, saved: draft.clone(), draft, file, config: None, pictures: Default::default(), names: Default::default(), height: 10 };
        c.follow(kb, settings);
        c
    }

    /// The file `which` of the configuration.
    fn of_file(which: ConfigFile, name: String, text: String, kb: &Keybindings, settings: &Settings) -> Self {
        let draft = Draft { subject: name, body: text, format: Format::Markdown, ..Draft::default() };
        let mut c = Self { config: Some(which), field: None, ..Self::new(draft, None, kb, settings) };
        // A theme is CSS, the phrases are text: near enough to Markdown
        c.editor.prefs.yaml = which.is_yaml();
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
        let rows = self.rows();
        let at = self.field.and_then(|f| rows.iter().position(|r| *r == f)).unwrap_or(rows.len());
        let parts = rows.len() + 1;
        self.field = rows.get((at + if forward { 1 } else { parts - 1 }) % parts).copied();
    }

    /// The fields shown: those of the copies on demand.
    pub fn rows(&self) -> Vec<usize> { if self.config.is_some() { vec![] } else if self.copies { vec![0, 1, 2, 3] } else { vec![0, 3] } }

    /// The buttons of the bar, the last one shows the copies; each with its action.
    pub fn bar(&self, texts: &Texts) -> Vec<(String, Place, &'static str)> {
        let copies = (!self.copies).then(|| (format!("[+ {} {}]", texts.get("field_cc"), texts.get("field_bcc")), Place::Compose, "show_copies"));
        BAR.iter().map(|(sign, place, id)| (format!("[{sign}]"), *place, *id)).chain(copies).collect()
    }

    /// Vi's normal or visual mode has the keys of the text.
    pub fn commands(&self) -> bool { self.field.is_none() && self.editor.commands() }
}

impl App {
    pub fn compose(&mut self, draft: Draft, file: Option<String>) {
        // The one being written goes to the drafts
        if !self.put_away() { return; }
        if self.in_settings() || self.in_contacts() { self.go_tab(0); }
        self.writing_in = self.tabs.id();
        self.compose = Some(Compose::new(draft, file, &self.kb, &self.settings));
        self.focus = Focus::Compose;
        self.status = Default::default();
    }

    /// Whether what is written is a file of the configuration.
    pub fn editing_file(&self) -> bool { self.compose.as_ref().is_some_and(|c| c.config.is_some()) }

    /// The file `which` of the configuration in a tab, in place of what was written.
    pub fn edit_file(&mut self, which: ConfigFile) {
        if self.compose.is_some() { self.close_compose(); }
        if self.compose.is_some() { return; }
        let read = self.engine.read_file(which, "");
        let Some((name, text)) = self.ok(read) else { return };
        // A profile of the user's may have been made for it
        self.load_settings();
        let at = self.tabs.add(Kind::File(name.clone()), None);
        self.writing_in = self.tabs.id_at(at).unwrap_or_default();
        self.compose = Some(Compose::of_file(which, name, text, &self.kb, &self.settings));
        self.go_tab(at);
    }

    /// What is written saved: a mail in the drafts; a file is closed too. False when it could not be.
    pub fn put_away(&mut self) -> bool {
        if !self.editing_file() { return self.save_draft(); }
        self.close_compose();
        self.compose.is_none()
    }

    pub fn new_mail(&mut self) {
        let draft = self.engine.new_draft(&self.account());
        if let Some(d) = self.ok(draft) { self.compose(d, None); }
    }

    /// The mail sent from the next account.
    pub fn next_sender(&mut self) {
        let accounts = self.engine.accounts();
        let Some(c) = &mut self.compose else { return };
        let at = accounts.iter().position(|a| a.name == c.draft.account).map_or(0, |i| i + 1);
        let Some(next) = accounts.into_iter().cycle().nth(at) else { return };
        c.draft.account = next.name;
        self.status = (format!("{}: {}", self.texts.get("field_from"), next.email), false);
    }

    /// The mail being written saved, if it changed. False when it could not be.
    pub fn save_draft(&mut self) -> bool {
        let Some(c) = &self.compose else { return true };
        let now = c.now();
        if now == c.saved { return true; }
        if let Some(which) = c.config {
            let saved = self.engine.save_file(which, &c.saved.body, &now.body);
            if self.ok(saved).is_none() { return false; }
            let name = now.subject.clone();
            if let Some(c) = &mut self.compose { c.saved = now; }
            self.load_settings();
            self.refresh();
            self.say_with("file_saved", &[("path", &name)]);
            return true;
        }
        let saved = self.engine.save_draft(c.file.as_deref(), &now);
        let Some(file) = self.ok(saved) else { return false };
        if let Some(c) = &mut self.compose { (c.file, c.saved) = (Some(file), now); }
        self.say("draft_saved");
        if self.source == Source::Drafts { self.reload(); }
        true
    }

    /// The mail being written closed: in the drafts if anything was written.
    pub fn close_compose(&mut self) {
        if !self.save_draft() {
            // A mail is kept open; a file that can't be read may be given up
            if self.editing_file() { self.popup = Some(Popup::Confirm { text: self.texts.with("file_drop", &[("detail", &self.status.0)]), then: Command::DropFile }); }
            return;
        }
        self.leave_compose();
    }

    /// What is written left as it is saved; a file goes with its tab.
    pub fn leave_compose(&mut self) {
        let file = self.editing_file();
        self.compose = None;
        self.focus = if self.reading.is_some() { Focus::Reader } else { Focus::Mails };
        if let Some(at) = (0..self.tabs.kinds().count()).find(|&i| file && self.tabs.id_at(i) == Some(self.writing_in)) { self.drop_tab(at); }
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
        match self.settings.undo_send_seconds { 0 => self.say("sending"), n => {
            self.leaves = Some((Instant::now() + Duration::from_secs(u64::from(n)), String::new()));
            self.say_leaving(n);
        } }
        self.job({ let (file, draft) = (file.clone(), draft.clone()); move |e| e.send(Some(&file), &draft) }, move |app, r| match r {
            Ok(true) => { app.say("sent"); app.refresh(); }
            // Taken back, or refused: it is written again
            r => {
                if app.compose.is_none() { app.compose(draft, Some(file)); }
                match r { Err(e) => app.error(&e), _ => app.say("send_undone") }
            }
        });
    }

    fn say_leaving(&mut self, seconds: u32) {
        self.say_undoable("sending_soon", &[("count", &seconds.to_string())], true);
        if let Some((_, said)) = &mut self.leaves { said.clone_from(&self.status.0); }
    }

    /// The seconds before the mail leaves told again when they change; whether they did.
    pub fn count_down(&mut self) -> bool {
        let Some((at, said)) = &self.leaves else { return false };
        // Something else was said meanwhile
        if *said != self.status.0 { self.leaves = None; return false; }
        let left = at.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32;
        if left == 0 { self.leaves = None; self.say("sending"); return true; }
        let before = self.status.0.clone();
        self.say_leaving(left);
        self.status.0 != before
    }

    pub fn show_copies(&mut self) { if let Some(c) = &mut self.compose { (c.copies, c.field) = (true, Some(1)); } }

    /// An image shown in the text where the cursor is, and sent with it.
    pub fn insert_image(&mut self, path: &str) {
        if path.trim().is_empty() { return; }
        if !is_image(path.trim().trim_matches(['\'', '"'])) { return self.error_text("error_not_image", path); }
        let before = self.compose.as_ref().map_or(0, |c| c.draft.attachments.len());
        self.attach(path);
        if let Some(c) = &mut self.compose && let Some(path) = c.draft.attachments.get(before).cloned() {
            c.editor.put_image(&path);
            c.field = None;
            if c.draft.attachments[..before].contains(&path) { c.draft.attachments.pop(); }
        }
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
    pub fn next_field(&mut self, forward: bool) -> bool { self.compose.as_mut().filter(|_| self.focus == Focus::Compose).map(|c| { if forward { c.take_name(); } c.step(forward); }).is_some() }

    // The keys

    /// A key that is no shortcut, in a field or the text.
    pub fn compose_key(&mut self, key: &KeyEvent) {
        let Some(c) = &mut self.compose else { return };
        if c.names_key(key) { return; }
        if let Some(n) = c.field {
            match key.code {
                KeyCode::Enter | KeyCode::Down => c.step(true),
                KeyCode::Up if n > 0 => c.step(false),
                KeyCode::Tab => c.step(true),
                KeyCode::BackTab => c.step(false),
                KeyCode::Esc => c.field = None,
                _ => { input::press(&mut c.fields[n], key); self.propose_names(); }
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

    pub fn paste(&mut self, text: &str) {
        match (&mut self.popup, &mut self.compose) {
            (Some(Popup::Contacts), _) => self.cards.paste(text),
            (Some(p), _) => p.paste(text),
            _ if self.renaming.is_some() => if let Some((_, input)) = &mut self.renaming { input::paste(input, text); },
            _ if self.finding.is_some() => self.paste_in_search(text),
            (None, Some(c)) if self.focus == Focus::Compose => match c.field {
                Some(n) => input::paste(&mut c.fields[n], text),
                None => c.editor.paste(&text.replace("\r\n", "\n").replace('\r', "\n")),
            },
            _ => {}
        }
    }
}
