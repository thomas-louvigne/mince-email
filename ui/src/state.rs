//! What the window shows, shared by its parts.

use crate::api::ask;
use crate::popup::Popup;
use leptos::prelude::*;
use leptos::task::spawn_local;
use mince_core::compose::Draft;
use mince_core::editor::Editor;
use mince_core::keybindings::Chord;
use mince_core::list::{rows, Row};
use mince_core::mail::{Envelope, Folder, FolderKind, MailId};
use mince_core::options::Own;
use mince_core::tabs::Tabs;
use mince_core::wire::{ConfigFile, Failure, Opened, Saved, Setup, Source};
use mince_core::Settings;
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
use std::future::Future;

/// The part with the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus { Folders, Mails, Reader, Thread, Attachments, Compose }

#[derive(Debug, Clone, Default)]
pub struct Status { pub text: String, pub error: bool, pub done: bool }

pub type Answer<T> = Result<T, Failure>;

/// The mail being written; its text is in `Ctx::editor`.
#[derive(Debug, Clone)]
pub struct Writing {
    pub draft: Draft,
    /// As it was opened or last saved.
    pub saved: Draft,
    pub file: Option<String>,
}

#[derive(Clone, Copy)]
pub struct Ctx {
    pub setup: RwSignal<Setup>,
    pub folders: RwSignal<Vec<Folder>>,
    pub source: RwSignal<Source>,
    pub mails: RwSignal<Vec<Envelope>>,
    pub drafts: RwSignal<Vec<Saved>>,
    pub unfolded: RwSignal<HashSet<String>>,
    pub rows: Memo<Vec<Row>>,
    pub row_at: RwSignal<usize>,
    pub opened: RwSignal<Option<Opened>>,
    pub writing: RwSignal<Option<Writing>>,
    pub editor: RwSignal<Option<Editor>, LocalStorage>,
    pub popup: RwSignal<Option<Popup>>,
    pub focus: RwSignal<Focus>,
    pub tabs: RwSignal<Tabs<Opened>>,
    /// The tab where a mail is being written.
    pub writing_in: RwSignal<u32>,
    /// The settings open on the form of a new account.
    pub adding: RwSignal<bool>,
    pub status: RwSignal<Status>,
    pub syncing: RwSignal<BTreeSet<String>>,
    pub chord: StoredValue<Chord>,
    /// A refresh runs; another was asked meanwhile.
    refreshing: StoredValue<(bool, bool)>,
}

impl Ctx {
    pub fn new() -> Self {
        let setup = RwSignal::new(Setup {
            settings: Settings::default(), accounts: vec![], texts: Default::default(), keybindings: Default::default(), theme: String::new(), own: Own::default(), wrong: None,
        });
        let (mails, unfolded) = (RwSignal::new(vec![]), RwSignal::new(HashSet::new()));
        Self {
            setup, mails, unfolded, folders: RwSignal::new(vec![]), source: RwSignal::default(), drafts: RwSignal::new(vec![]),
            rows: Memo::new(move |_| mails.with(|m| unfolded.with(|u| rows(m, setup.with(|s| s.settings.conversations), u)))),
            row_at: RwSignal::new(0), opened: RwSignal::new(None), writing: RwSignal::new(None), editor: RwSignal::new_local(None), popup: RwSignal::new(None),
            focus: RwSignal::new(Focus::Mails), tabs: RwSignal::default(), writing_in: RwSignal::new(0), adding: RwSignal::new(false), status: RwSignal::default(), syncing: RwSignal::default(), chord: StoredValue::default(), refreshing: StoredValue::default(),
        }
    }

    // Texts

    pub fn t(&self, key: &str) -> String { self.setup.with(|s| s.texts.get(key).to_string()) }

    pub fn with_values(&self, key: &str, values: &[(&str, &str)]) -> String { self.setup.with(|s| s.texts.with(key, values)) }

    pub fn say(&self, text: String) { self.status.set(Status { text, ..Status::default() }); }

    /// What was awaited has worked: told so that it is not missed.
    pub fn succeed(&self, text: String) { self.status.set(Status { text, done: true, ..Status::default() }); }

    pub fn fail_with(&self, key: &str, detail: &str) { self.status.set(Status { text: self.with_values(key, &[("detail", detail)]), error: true, done: false }); }

    pub fn fail(&self, e: &Failure) { self.fail_with(&e.key, &e.detail); }

    /// `work` done while the window goes on; its failure is told.
    pub fn run(self, work: impl Future<Output = Answer<()>> + 'static) {
        spawn_local(async move { if let Err(e) = work.await { self.fail(&e); } });
    }

    // What the program has

    pub async fn load_setup(self) -> Answer<()> {
        let setup: Setup = ask("setup", json!({})).await?;
        if let Some(wrong) = &setup.wrong { self.fail_with("settings_wrong", wrong); }
        self.chord.set_value(Chord::default());
        self.editor.update(|e| if let Some(e) = e { crate::editor::follow(e, &setup); });
        self.setup.set(setup);
        Ok(())
    }

    pub async fn set_settings(self, settings: Settings) -> Answer<()> {
        ask::<()>("set_settings", json!({ "settings": settings })).await?;
        self.load_setup().await
    }

    /// The files changed by hand read again.
    pub async fn reload_files(self) -> Answer<()> {
        if ask::<bool>("reload", json!({})).await? {
            self.load_setup().await?;
            self.forget_accounts();
            self.refresh().await?;
            self.say(self.t("files_reloaded"));
        }
        Ok(())
    }

    /// The mails of the accounts that are no more are not shown.
    pub fn forget_accounts(self) {
        let known = |o: &Opened| self.setup.with_untracked(|s| s.accounts.iter().any(|a| a.name == o.mail.envelope.id.account));
        if self.opened.with_untracked(|o| o.as_ref().is_some_and(|o| !known(o))) { self.opened.set(None); self.focus.set(Focus::Mails); }
        self.tabs.update(|t| t.forget(known));
    }

    /// A file of the configuration opened in the text editor of the user.
    pub async fn edit_file(self, which: ConfigFile) -> Answer<()> {
        let path: String = ask("edit_file", json!({ "which": which })).await?;
        // A profile or a theme of the user's may have been made for it
        self.load_setup().await?;
        self.say(self.with_values("file_opened", &[("path", &path)]));
        Ok(())
    }

    /// The folders and the mails read again. Asked many times at once, it is done twice.
    pub async fn refresh(self) -> Answer<()> {
        if self.refreshing.with_value(|r| r.0) { self.refreshing.update_value(|r| r.1 = true); return Ok(()); }
        let mut result = Ok(());
        loop {
            self.refreshing.set_value((true, false));
            if let Err(e) = self.refresh_once().await { result = Err(e); }
            if !self.refreshing.with_value(|r| r.1) { break; }
        }
        self.refreshing.set_value((false, false));
        result
    }

    async fn refresh_once(self) -> Answer<()> {
        let folders: Vec<Folder> = ask("folders", json!({})).await?;
        let gone = match self.source.get_untracked() {
            Source::None => true,
            Source::Folder { account, name } => !folders.iter().any(|f| f.account == account && f.name == name),
            Source::Inboxes => self.setup.with_untracked(|s| s.accounts.len() < 2),
            _ => false,
        };
        let shared = self.setup.with_untracked(|s| s.accounts.len() > 1).then_some(Source::Inboxes);
        let inbox = folders.iter().find(|f| f.kind == FolderKind::Inbox).map(|f| Source::Folder { account: f.account.clone(), name: f.name.clone() });
        self.folders.set(folders);
        if gone { self.source.set(shared.or(inbox).unwrap_or_default()); }
        self.reload().await
    }

    /// The mails of the list read again, the cursor on the same one.
    pub async fn reload(self) -> Answer<()> {
        let source = self.source.get_untracked();
        if source == Source::Drafts { self.drafts.set(ask("drafts", json!({})).await?); }
        let mails: Vec<Envelope> = ask("mails", json!({ "source": source })).await?;
        // Another folder was opened meanwhile
        if self.source.get_untracked() != source { return Ok(()); }
        let here = self.selected().map(|e| e.id);
        self.mails.set(mails);
        let at = here.and_then(|id| self.rows.with_untracked(|r| self.mails.with_untracked(|m| r.iter().position(|r| m[r.mail].id == id))));
        self.row_at.set(at.unwrap_or(self.row_at.get_untracked().min(self.lines().saturating_sub(1))));
        Ok(())
    }

    /// The mails of `source` shown, the cursor on the first one.
    pub fn show(self, source: Source) {
        self.unfolded.update(HashSet::clear);
        self.mails.set(vec![]);
        self.row_at.set(0);
        self.source.set(source);
        self.run(self.reload());
    }

    /// How many lines the list has.
    pub fn lines(&self) -> usize { if self.source.get_untracked() == Source::Drafts { self.drafts.with_untracked(Vec::len) } else { self.rows.with_untracked(Vec::len) } }

    /// The mail of the line of the cursor.
    pub fn selected(&self) -> Option<Envelope> {
        let mail = self.rows.with_untracked(|r| r.get(self.row_at.get_untracked()).map(|r| r.mail))?;
        self.mails.with_untracked(|m| m.get(mail).cloned())
    }

    /// The mail the actions are done on: the one read when it has the keyboard, else that of the list.
    pub fn current(&self) -> Option<Envelope> {
        let reading = matches!(self.focus.get_untracked(), Focus::Reader | Focus::Thread | Focus::Attachments);
        reading.then(|| self.opened.with_untracked(|o| o.as_ref().map(|o| o.mail.envelope.clone()))).flatten().or_else(|| self.selected())
    }

    /// The account in use: that of the folder, else of the mail, else the first one.
    pub fn account(&self) -> String {
        match self.source.get_untracked() {
            Source::Folder { account, .. } => account,
            _ => self.selected().map(|e| e.id.account).or_else(|| self.setup.with_untracked(|s| s.accounts.first().map(|a| a.name.clone()))).unwrap_or_default(),
        }
    }

    /// The mail `id` shown, marked read when the settings say so.
    pub async fn read(self, id: MailId, images: bool) -> Answer<()> {
        let tab = self.tabs.with_untracked(|t| t.id());
        let opened: Opened = ask("read", json!({ "id": id, "images": images })).await?;
        // Another tab was put in front meanwhile
        if self.tabs.with_untracked(|t| t.id()) != tab { return Ok(()); }
        self.tabs.update(|t| t.rename(&opened.mail.envelope.subject));
        let mark = self.setup.with_untracked(|s| s.settings.mark_read) && !opened.mail.envelope.flags.seen;
        self.opened.set(Some(opened));
        self.focus.set(Focus::Reader);
        if mark { self.act(id, mince_core::wire::Action::Seen(true)).await?; }
        Ok(())
    }

    pub async fn act(self, id: MailId, action: mince_core::wire::Action) -> Answer<()> {
        use mince_core::wire::Action;
        ask::<()>("act", json!({ "id": id, "action": action })).await?;
        let here = self.opened.with_untracked(|o| o.as_ref().is_some_and(|o| o.mail.envelope.id == id));
        match action {
            _ if !here => {}
            Action::Seen(on) => self.opened.update(|o| if let Some(o) = o { o.mail.envelope.flags.seen = on; }),
            Action::Star(on) => self.opened.update(|o| if let Some(o) = o { o.mail.envelope.flags.starred = on; }),
            _ if self.tabs.with_untracked(|t| t.at()) > 0 => self.close_tab(self.tabs.with_untracked(|t| t.at())).await?,
            _ => { self.opened.set(None); self.focus.set(Focus::Mails); }
        }
        if !matches!(action, Action::Seen(_) | Action::Star(_)) { self.tabs.update(|t| t.forget(|o| o.mail.envelope.id != id)); }
        self.refresh().await
    }
}
