//! What the terminal interface shows, and how it hears of the background.

use super::attachments::{Look, Which};
use super::{compose::Compose, contacts::Cards, drag::Held, popup::Popup, tabs::Kept};
use crate::notify;
use mince_backend::{Engine, Error, Event};
use mince_core::phrases::Phrases;
use mince_core::i18n::Texts;
use mince_core::folders::nested;
use mince_core::keybindings::{Chord, Keybindings};
use mince_core::line::row_of;
use mince_core::list::{account_in_use, apply, rows, Row};
use mince_core::mail::{Envelope, Folder, FolderKind, Mail, MailId};
pub use mince_core::wire::Source;
use mince_core::wire::{Action, Saved};
use mince_core::tabs::Tabs;
use mince_core::{Format, Settings};
use ratatui::layout::Rect;
use ratatui::widgets::ListState;
use ratatui_image::picker::Picker;
use std::hash::{BuildHasher, RandomState};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

/// What has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus { Folders, Mails, Reader, Thread, Attachments, Compose }

/// A line of the frame of the folders.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry { Inboxes, Starred, Drafts, Account(String), Folder(Folder) }

/// The mail shown.
pub struct Reading {
    pub mail: Mail,
    pub format: Format,
    pub scroll: u16,
    /// The other mails of its conversation, itself with them.
    pub thread: Vec<Envelope>,
    pub thread_at: usize,
    pub attachment_at: usize,
}

/// What a job of the background does to the interface once done.
type Done = Box<dyn FnOnce(&mut App) + Send>;

pub struct App {
    pub engine: Arc<Engine>,
    events: Receiver<Event>,
    jobs: (Sender<Done>, Receiver<Done>),
    /// The jobs not done yet.
    pub running: usize,

    pub settings: Settings,
    pub texts: Texts,
    pub phrases: Phrases,
    /// The number at random that chooses among them, another for each folder shown.
    pub luck: usize,
    pub kb: Keybindings,
    pub chord: Chord,

    pub entries: Vec<Entry>,
    pub entry_at: usize,
    pub source: Source,
    /// What the list showed before a search, and the mail of its cursor.
    pub before_search: Option<(Source, Option<MailId>)>,
    pub mails: Vec<Envelope>,
    pub drafts: Vec<Saved>,
    pub rows: Vec<Row>,
    pub unfolded: HashSet<String>,
    pub row_at: usize,
    /// The mails selected.
    pub picked: HashSet<MailId>,
    /// What is shown but not done yet on the server.
    pub pending: Vec<(HashSet<MailId>, Action)>,
    /// Where the two long lists are scrolled to.
    pub folder_list: ListState,
    pub mail_list: ListState,
    pub reading: Option<Reading>,
    /// The attachments saved since the program started, and where.
    pub saved: HashMap<Which, PathBuf>,
    pub looked: Option<Look>,
    /// How the terminal shows images.
    pub picker: Picker,
    pub compose: Option<Compose>,
    pub popup: Option<Popup>,
    /// The folder whose name is being changed in its line, and what is typed.
    pub renaming: Option<(Folder, super::input::Input)>,
    /// What is typed in the line of the search, when it has the keyboard.
    pub finding: Option<super::input::Input>,
    pub cards: Cards,
    pub held: Option<Held>,
    pub tabs: Tabs<Kept>,
    /// The tab where a mail is being written.
    pub writing_in: u32,
    pub focus: Focus,

    /// The line at the bottom, and whether it tells an error.
    pub status: (String, bool),
    /// The success last told: drawn in green while it is the line at the bottom.
    pub cheered: String,
    /// What was last told with the shortcut that undoes it.
    pub undoable: String,
    /// When the mail just sent leaves, and what the line says of it: counted down while it is there.
    pub leaves: Option<(Instant, String)>,
    pub syncing: BTreeSet<String>,
    /// The accounts whose last synchronisation failed.
    pub failing: BTreeSet<String>,
    pub clipboard: Option<String>,
    pub notify: fn(&str, &str),
    pub show_file: fn(&Path) -> Result<(), Error>,
    pub quit: bool,
    /// Where each part was drawn last, for the mouse.
    pub areas: Vec<(Rect, Focus)>,
    pub tab_bar: Rect,
    pub search_bar: Rect,
}

impl App {
    pub fn new(engine: Arc<Engine>, events: Receiver<Event>) -> Self {
        let mut app = Self {
            events, jobs: channel(), running: 0, settings: Settings::default(), texts: Texts::default(), phrases: Phrases::default(), luck: 0, kb: Keybindings::default(), chord: Chord::default(),
            entries: vec![], entry_at: 0, source: Source::None, before_search: None, mails: vec![], drafts: vec![], rows: vec![], unfolded: HashSet::new(), row_at: 0, picked: HashSet::new(), pending: vec![], folder_list: ListState::default(), mail_list: ListState::default(),
            reading: None, saved: HashMap::new(), looked: None, picker: Picker::halfblocks(), compose: None, popup: None, renaming: None, finding: None, cards: Cards::default(), held: None, tabs: Tabs::default(), writing_in: 0, focus: Focus::Mails, status: Default::default(), cheered: String::new(), undoable: String::new(), leaves: None, syncing: BTreeSet::new(), failing: BTreeSet::new(), clipboard: None,
            notify: |_, _| (), show_file: |_| Ok(()), quit: false, areas: vec![], tab_bar: Rect::ZERO, search_bar: Rect::ZERO, engine,
        };
        app.load_settings();
        app.refresh();
        app.load_contacts();
        app.open_inbox();
        if let Some(wrong) = app.engine.files.settings().1 { app.error_text("settings_wrong", &wrong); }
        app
    }

    /// The settings as they are now, with the shortcuts and the language they name.
    pub fn load_settings(&mut self) {
        self.settings = self.engine.settings();
        self.texts = self.engine.files.texts(&self.settings.language);
        self.phrases = self.engine.phrases();
        self.kb = self.engine.files.keybindings(&self.settings.keybindings);
        self.chord = Chord::default();
        if let Some(c) = &mut self.compose { c.follow(&self.kb, &self.settings); }
    }

    // Texts

    pub fn t(&self, key: &str) -> String { self.texts.get(key).to_string() }

    pub fn say(&mut self, key: &str) { self.status = (self.t(key), false); }

    pub fn say_with(&mut self, key: &str, values: &[(&str, &str)]) { self.status = (self.texts.with(key, values), false); }

    /// What was awaited has worked: told in green, so that it is not missed.
    pub fn cheer(&mut self, text: String) { self.cheered = format!("✓ {text}"); self.status = (self.cheered.clone(), false); }

    pub fn error_text(&mut self, key: &str, detail: &str) { self.status = (self.texts.with(key, &[("detail", detail)]), true); }

    pub fn error(&mut self, e: &Error) { let (key, detail) = e.text(); self.error_text(key, detail); }

    /// The value of `r`; an error is told.
    pub fn ok<T>(&mut self, r: Result<T, Error>) -> Option<T> {
        match r { Ok(v) => Some(v), Err(e) => { self.error(&e); None } }
    }

    // The background

    /// `work` done away from the interface, then `then` with what it gives.
    pub fn job<T: Send + 'static>(&mut self, work: impl FnOnce(&Engine) -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        let (engine, done) = (self.engine.clone(), self.jobs.0.clone());
        self.running += 1;
        std::thread::spawn(move || { let result = work(&engine); let _ = done.send(Box::new(move |app| then(app, result))); });
    }

    /// What the background has to say; whether there was anything.
    pub fn listen(&mut self) -> bool {
        let done: Vec<Done> = self.jobs.1.try_iter().collect();
        let events: Vec<Event> = self.events.try_iter().collect();
        let any = !done.is_empty() || !events.is_empty();
        for d in done { self.running -= 1; d(self); }
        // Many changes at once are looked at once
        let mut changed = false;
        for e in events {
            match e {
                Event::Changed => changed = true,
                Event::Contacts => self.load_contacts(),
                Event::Importing(done, all) => if self.cards.importing { self.say_with("import_progress", &[("done", &done.to_string()), ("all", &all.to_string())]); },
                Event::Syncing(account, true) => { self.failing.remove(&account); self.syncing.insert(account); }
                Event::Syncing(account, false) => { self.syncing.remove(&account); changed = true; }
                Event::New(mails) => { self.tell_new(&mails); changed = true; }
                Event::Failed(account, e) => { self.error(&e); self.status.0 = format!("{account} · {}", self.status.0); self.failing.insert(account); }
            }
        }
        if changed { self.refresh(); }
        self.count_down() || any
    }

    fn tell_new(&mut self, mails: &[Envelope]) {
        if !self.settings.notifications { return; }
        let (title, body) = notify::news(&self.texts, mails);
        (self.notify)(&title, &body);
    }

    // The folders and the mails

    /// The folders and the mails of the list read again, the cursors on the same ones.
    pub fn refresh(&mut self) {
        // The contacts and the colours of the tags follow the accounts and the folders
        self.settings = self.engine.settings();
        let folders = self.engine.folders();
        let folders = self.ok(folders).unwrap_or_default();
        let here = self.entries.get(self.entry_at).cloned();
        let accounts = self.engine.mailboxes();
        self.entries = if accounts.len() > 1 { vec![Entry::Inboxes] } else { vec![] };
        self.entries.extend([Entry::Starred, Entry::Drafts]);
        for a in accounts {
            self.entries.push(Entry::Account(a.name.clone()));
            let own: Vec<Folder> = folders.iter().filter(|f| f.account == a.name).cloned().collect();
            self.entries.extend(nested(&own).into_iter().map(|n| Entry::Folder(n.folder)));
        }
        let same = |a: &Entry, b: &Entry| match (a, b) { (Entry::Folder(a), Entry::Folder(b)) => a.account == b.account && a.name == b.name, _ => a == b };
        self.entry_at = here.and_then(|h| self.entries.iter().position(|e| same(e, &h))).unwrap_or(0);
        // Its account is gone, or is the first one
        let gone = match &self.source { Source::None => true, Source::Folder { account, name } => !folders.iter().any(|f| f.account == *account && f.name == *name), _ => false };
        if gone { self.source = Source::None; self.open_inbox(); }
        self.reload();
    }

    /// The mails of the list read again.
    pub fn reload(&mut self) {
        let here = self.selected().map(|e| e.id.clone());
        let found = match &self.source {
            Source::Drafts => { self.drafts = self.engine.drafts(); Ok(vec![]) }
            source => self.engine.mails(source),
        };
        self.mails = self.ok(found).unwrap_or_default();
        for (ids, action) in &self.pending { apply(&mut self.mails, ids, action); }
        if !self.picked.is_empty() { let there: HashSet<&MailId> = self.mails.iter().map(|e| &e.id).collect(); self.picked.retain(|id| there.contains(id)); }
        self.fold();
        if let Some(id) = here { self.select(&id); }
    }

    /// The lines of the list made again.
    pub fn fold(&mut self) {
        self.rows = rows(&self.mails, self.settings.conversations, &self.unfolded);
        self.row_at = self.row_at.min(self.lines().saturating_sub(1));
    }

    /// How many lines the list has.
    pub fn lines(&self) -> usize { if self.source == Source::Drafts { self.drafts.len() } else { self.rows.len() } }

    /// The mail of the line of the cursor.
    pub fn selected(&self) -> Option<&Envelope> { self.rows.get(self.row_at).and_then(|r| self.mails.get(r.mail)) }

    pub fn select(&mut self, id: &MailId) {
        if let Some(at) = self.rows.iter().position(|r| self.mails[r.mail].id == *id) { self.row_at = at; }
    }

    /// The mails of `source` shown, the cursor on the first one.
    pub fn show(&mut self, source: Source) {
        self.before_search = match (&source, self.before_search.take()) {
            (Source::Search(_), None) => Some((self.source.clone(), self.selected().map(|e| e.id.clone()))),
            (Source::Search(_), before) => before,
            _ => None,
        };
        self.source = source;
        // Each one has keys of its own, made at random
        self.luck = RandomState::new().hash_one(0) as usize;
        self.row_at = 0;
        self.mails.clear();
        self.rows.clear();
        self.unfolded.clear();
        self.picked.clear();
        self.reload();
    }

    /// The results of a search left for what was shown before, its cursor too.
    pub fn leave_search(&mut self) {
        let Some((source, id)) = self.before_search.take() else { return };
        self.show(source);
        if let Some(id) = id { self.select(&id); }
    }

    /// The cursor on the first line that stands for one of the mails `ids`.
    pub fn select_one_of(&mut self, ids: &[MailId]) { if let Some(at) = row_of(&self.mails, &self.rows, ids) { self.row_at = at; } }

    /// What was told goes with the next key, but an error or what can be undone
    /// stays while only the cursor moves.
    pub fn quiet(&mut self, only_moves: bool) {
        let kept = self.status.1 || (!self.status.0.is_empty() && self.status.0 == self.undoable);
        if !(only_moves && kept) { self.status = Default::default(); }
    }

    fn open_inbox(&mut self) {
        let Some(at) = self.entries.iter().position(|e| *e == Entry::Inboxes || matches!(e, Entry::Folder(f) if f.kind == FolderKind::Inbox)) else { return };
        self.open_entry(at);
    }

    /// The line `at` of the folders opened; false for a title.
    pub fn open_entry(&mut self, at: usize) -> bool {
        let source = match self.entries.get(at) {
            Some(Entry::Inboxes) => Source::Inboxes,
            Some(Entry::Starred) => Source::Starred,
            Some(Entry::Drafts) => Source::Drafts,
            Some(Entry::Folder(f)) => Source::Folder { account: f.account.clone(), name: f.name.clone() },
            _ => return false,
        };
        self.entry_at = at;
        self.show(source);
        true
    }

    /// The account in use: that of the folder, else of the mail, else the first one.
    pub fn account(&self) -> String {
        account_in_use(&self.source, self.selected(), &self.engine.mailboxes()).to_string()
    }

    /// The mail the actions are done on: the one read when it has the keyboard, else that of the list.
    pub fn current(&self) -> Option<&Envelope> {
        match (&self.reading, self.focus) {
            (Some(r), Focus::Reader | Focus::Attachments) => Some(&r.mail.envelope),
            (Some(r), Focus::Thread) => r.thread.get(r.thread_at),
            _ => self.selected(),
        }
    }
}
