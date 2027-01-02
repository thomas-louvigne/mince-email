//! What the window shows, shared by its parts.

use crate::api::ask;
use crate::contacts::Cards;
use crate::drag::Drag;
use crate::popup::Popup;
use leptos::prelude::*;
use leptos::task::spawn_local;
use mince_core::account::{mailboxes, Account};
use mince_core::compose::Draft;
use mince_core::editor::Editor;
use mince_core::keybindings::Chord;
use mince_core::line::row_of;
use mince_core::list::{account_in_use, apply, rows, Row};
use mince_core::mail::{Envelope, Folder, FolderKind, MailId};
use mince_core::options::Own;
use mince_core::tabs::Tabs;
use mince_core::wire::{Action, ConfigFile, Failure, Opened, Saved, Setup, Source};
use mince_core::Settings;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;

/// The part with the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus { Folders, Mails, Reader, Thread, Attachments, Compose }

#[derive(Debug, Clone, Default)]
pub struct Status { pub text: String, pub error: bool, pub done: bool, /** A button undoes it, for so many seconds. */ pub undo: Option<u32>, /** A mail leaves at the end of them: they are counted down. */ pub leaves: bool }

/// Where the list is with its mails: none to show does not mean there are none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing { Loading, Ready, Failed }

pub type Answer<T> = Result<T, Failure>;

/// The mail being written; its text is in `Ctx::editor`.
#[derive(Debug, Clone)]
pub struct Writing {
    pub draft: Draft,
    /// As it was opened or last saved.
    pub saved: Draft,
    pub file: Option<String>,
    /// Not a mail but this file of the configuration: its name is the subject, its text the body.
    pub config: Option<ConfigFile>,
    /// The fields of the copies are shown, even empty.
    pub copies: bool,
}

#[derive(Clone, Copy)]
pub struct Ctx {
    pub setup: RwSignal<Setup>,
    pub folders: RwSignal<Vec<Folder>>,
    pub source: RwSignal<Source>,
    pub listing: RwSignal<Listing>,
    /// What the list showed before a search, and the mail of its cursor.
    before_search: StoredValue<Option<(Source, Option<MailId>)>>,
    pub mails: RwSignal<Vec<Envelope>>,
    pub drafts: RwSignal<Vec<Saved>>,
    pub unfolded: RwSignal<HashSet<String>>,
    pub rows: Memo<Vec<Row>>,
    pub row_at: RwSignal<usize>,
    /// The mails selected, and the last line that was.
    pub picked: RwSignal<HashSet<MailId>>,
    pub anchor: StoredValue<usize>,
    /// How many lines the list shows at once.
    pub page: StoredValue<usize>,
    /// A button of the mail read is pressed: it is about that mail, whatever is selected.
    pub only_read: StoredValue<bool>,
    /// What is shown but not done yet on the server.
    pub pending: StoredValue<Vec<(HashSet<MailId>, Action)>>,
    pub opened: RwSignal<Option<Opened>>,
    /// The attachments saved since the window opened, by mail and place there, and where.
    pub saved: RwSignal<HashMap<(MailId, usize), String>>,
    pub writing: RwSignal<Option<Writing>>,
    pub editor: RwSignal<Option<Editor>, LocalStorage>,
    pub popup: RwSignal<Option<Popup>>,
    /// The folder whose name is being changed in its line, and what is typed.
    pub renaming: RwSignal<Option<(Folder, String)>>,
    pub drag: Drag,
    pub cards: Cards,
    pub focus: RwSignal<Focus>,
    pub tabs: RwSignal<Tabs<Opened>>,
    /// The tab where a mail is being written.
    pub writing_in: RwSignal<u32>,
    /// The settings open on the form of a new account.
    pub adding: RwSignal<bool>,
    pub status: RwSignal<Status>,
    pub syncing: RwSignal<BTreeSet<String>>,
    /// The accounts whose last synchronisation failed, and why.
    pub failing: RwSignal<BTreeMap<String, String>>,
    pub chord: StoredValue<Chord>,
    /// A refresh runs; another was asked meanwhile.
    refreshing: StoredValue<(bool, bool)>,
}

impl Ctx {
    pub fn new() -> Self {
        let setup = RwSignal::new(Setup {
            settings: Settings::default(), accounts: vec![], texts: Default::default(), keybindings: Default::default(), theme: String::new(), own: Own::default(), signatures: vec![], phrases: Default::default(), wrong: None,
        });
        let (mails, unfolded) = (RwSignal::new(vec![]), RwSignal::new(HashSet::new()));
        Self {
            setup, mails, unfolded, folders: RwSignal::new(vec![]), source: RwSignal::default(), listing: RwSignal::new(Listing::Loading), before_search: StoredValue::default(), drafts: RwSignal::new(vec![]),
            rows: Memo::new(move |_| mails.with(|m| unfolded.with(|u| rows(m, setup.with(|s| s.settings.conversations), u)))),
            row_at: RwSignal::new(0), picked: RwSignal::default(), anchor: StoredValue::default(), page: StoredValue::new(1), only_read: StoredValue::default(), pending: StoredValue::default(), opened: RwSignal::new(None), saved: RwSignal::default(), writing: RwSignal::new(None), editor: RwSignal::new_local(None), popup: RwSignal::new(None), renaming: RwSignal::new(None), cards: Cards::new(setup), drag: Drag::default(),
            focus: RwSignal::new(Focus::Mails), tabs: RwSignal::default(), writing_in: RwSignal::new(0), adding: RwSignal::new(false), status: RwSignal::default(), syncing: RwSignal::default(), failing: RwSignal::default(), chord: StoredValue::default(), refreshing: StoredValue::default(),
        }
    }

    // Texts

    pub fn t(&self, key: &str) -> String { self.setup.with(|s| s.texts.get(key).to_string()) }

    pub fn with_values(&self, key: &str, values: &[(&str, &str)]) -> String { self.setup.with(|s| s.texts.with(key, values)) }

    pub fn say(&self, text: String) { self.status.set(Status { text, ..Status::default() }); }

    /// What was awaited has worked: told so that it is not missed.
    pub fn succeed(&self, text: String) { self.status.set(Status { text, done: true, ..Status::default() }); }

    pub fn fail_with(&self, key: &str, detail: &str) { self.status.set(Status { text: self.with_values(key, &[("detail", detail)]), error: true, ..Status::default() }); }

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

    /// What was told goes with the next key, but an error or what can be undone
    /// stays while only the cursor moves.
    pub fn quiet(&self, only_moves: bool) {
        let kept = self.status.with_untracked(|s| s.error || s.undo.is_some());
        if !(only_moves && kept) { self.status.set(Default::default()); }
    }

    /// The mails of the accounts that are no more are not shown.
    pub fn forget_accounts(self) {
        let known = |o: &Opened| self.setup.with_untracked(|s| s.accounts.iter().any(|a| a.name == o.mail.envelope.id.account));
        if self.opened.with_untracked(|o| o.as_ref().is_some_and(|o| !known(o))) { self.opened.set(None); self.focus.set(Focus::Mails); }
        self.tabs.update(|t| t.forget(known));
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
        if result.is_err() { self.listing.set(Listing::Failed); }
        result
    }

    async fn refresh_once(self) -> Answer<()> {
        let folders: Vec<Folder> = ask("folders", json!({})).await?;
        let gone = match self.source.get_untracked() {
            Source::None => true,
            Source::Folder { account, name } => !folders.iter().any(|f| f.account == account && f.name == name),
            Source::Inboxes => self.setup.with_untracked(|s| mailboxes(&s.accounts).count() < 2),
            _ => false,
        };
        let shared = self.setup.with_untracked(|s| mailboxes(&s.accounts).count() > 1).then_some(Source::Inboxes);
        let inbox = folders.iter().find(|f| f.kind == FolderKind::Inbox).map(|f| Source::Folder { account: f.account.clone(), name: f.name.clone() });
        self.folders.set(folders);
        if gone { self.source.set(shared.or(inbox).unwrap_or_default()); }
        self.reload().await
    }

    /// The mails of the list read again, the cursor on the same one.
    pub async fn reload(self) -> Answer<()> {
        let source = self.source.get_untracked();
        let done = self.reload_from(&source).await;
        if self.source.get_untracked() == source { self.listing.set(if done.is_ok() { Listing::Ready } else { Listing::Failed }); }
        done
    }

    async fn reload_from(self, source: &Source) -> Answer<()> {
        if *source == Source::Drafts { self.drafts.set(ask("drafts", json!({})).await?); }
        let mut mails: Vec<Envelope> = ask("mails", json!({ "source": source })).await?;
        // Another folder was opened meanwhile
        if self.source.get_untracked() != *source { return Ok(()); }
        let here = self.selected().map(|e| e.id);
        self.pending.with_value(|p| for (ids, action) in p { apply(&mut mails, ids, action); });
        if self.picked.with_untracked(|p| !p.is_empty()) {
            let there: HashSet<&MailId> = mails.iter().map(|e| &e.id).collect();
            self.picked.update(|p| p.retain(|id| there.contains(id)));
        }
        self.mails.set(mails);
        self.row_at.set(self.row_at.get_untracked().min(self.lines().saturating_sub(1)));
        if let Some(id) = here { self.put_cursor(&id); }
        Ok(())
    }

    /// The cursor on the line of the mail `id`, if it has one.
    pub fn put_cursor(&self, id: &MailId) {
        let at = self.rows.with_untracked(|r| self.mails.with_untracked(|m| r.iter().position(|r| m[r.mail].id == *id)));
        if let Some(at) = at { self.row_at.set(at); }
    }

    /// The cursor on the first line that stands for one of the mails `ids`.
    pub fn put_cursor_on_one_of(&self, ids: &[MailId]) {
        let at = self.rows.with_untracked(|r| self.mails.with_untracked(|m| row_of(m, r, ids)));
        if let Some(at) = at { self.row_at.set(at); }
    }

    /// The mails of `source` shown, the cursor on the first one.
    pub fn show(self, source: Source) {
        let here = (self.source.get_untracked(), self.selected().map(|e| e.id));
        self.before_search.update_value(|b| *b = match (&source, b.take()) {
            (Source::Search(_), None) => Some(here),
            (Source::Search(_), before) => before,
            _ => None,
        });
        // While a search is typed, the mails found stay until the next ones come
        if matches!((&source, self.source.get_untracked()), (Source::Search(_), Source::Search(_))) {
            self.picked.update(HashSet::clear);
            self.row_at.set(0);
            self.source.set(source);
        } else { self.go_to(source); }
        self.run(self.reload());
    }

    /// The results of a search left for what was shown before, its cursor too.
    pub fn leave_search(self) {
        let (source, id) = self.before_search.try_update_value(Option::take).flatten().unwrap_or_default();
        self.go_to(source);
        self.run(async move {
            self.refresh().await?;
            if let Some(id) = id { self.put_cursor(&id); }
            Ok(())
        });
    }

    fn go_to(self, source: Source) {
        self.listing.set(Listing::Loading);
        self.unfolded.update(HashSet::clear);
        self.picked.update(HashSet::clear);
        self.mails.set(vec![]);
        self.row_at.set(0);
        self.source.set(source);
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
        reading.then(|| self.opened.with_untracked(|o| o.as_ref().map(|o| o.mail.envelope.clone()))).flatten().filter(|e| !self.leaving(&e.id)).or_else(|| self.selected())
    }

    /// The account in use: that of the folder, else of the mail, else the first one.
    pub fn account(&self) -> String {
        let mine: Vec<Account> = self.setup.with_untracked(|s| mailboxes(&s.accounts).cloned().collect());
        account_in_use(&self.source.get_untracked(), self.selected().as_ref(), &mine).to_string()
    }

    /// The mail `id` shown, with the keyboard.
    pub async fn read(self, id: MailId, images: bool) -> Answer<()> {
        // It takes the place of the mail being written, which waits in the drafts
        if untrack(|| self.writing_here()) {
            self.close_compose().await?;
        }
        self.focus.set(Focus::Reader);
        self.load(id, images).await
    }

    /// The mail `id` shown, marked read when the settings say so.
    pub async fn load(self, id: MailId, images: bool) -> Answer<()> {
        let tab = self.tabs.with_untracked(|t| t.id());
        let mut opened: Opened = ask("read", json!({ "id": id, "images": images })).await?;
        // Another tab was put in front meanwhile, or the mail is already sorted
        if self.tabs.with_untracked(|t| t.id()) != tab || self.leaving(&id) { return Ok(()); }
        self.tabs.update(|t| t.rename(&opened.mail.envelope.subject));
        let mark = self.marked(&mut opened);
        self.opened.set(Some(opened));
        if mark { self.mark_read(id).await?; }
        Ok(())
    }

    /// Whether the mail is to be marked read on the server; it is here.
    pub fn marked(&self, opened: &mut Opened) -> bool {
        let mark = self.setup.with_untracked(|s| s.settings.mark_read) && !opened.mail.envelope.flags.seen;
        opened.mail.envelope.flags.seen |= mark;
        mark
    }

    pub async fn mark_read(self, id: MailId) -> Answer<()> {
        ask::<()>("mark_read", json!({ "id": id })).await?;
        self.refresh().await
    }
}
