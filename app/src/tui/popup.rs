//! What opens over the screen: a list to choose from, a question, the settings.

use super::input::{self, Input};
use super::settings::Panel;
use super::state::{App, Focus};
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::wire::{Action, Source};
use mince_core::keybindings::{display, AppAction, ComposeAction, ContactAction, EditorAction, MailAction, Place};
use mince_core::contact::ContactId;
use mince_core::mail::{Envelope, Folder, MailId};
use mince_core::names::fold;

/// What a line chosen, or a yes, does.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    None,
    App(AppAction),
    Mail(MailAction),
    Compose(ComposeAction),
    Editor(EditorAction),
    /// The name of the folder to change, in its line.
    Rename(Folder),
    Act(Vec<MailId>, Action),
    DeleteDraft(String),
    DeleteAllSpam(Source),
    EmptyTrash(Source),
    /// Every mail of this folder of the account marked read, or not.
    MarkAll(String, String, bool),
    /// The rules followed by the mails of this folder of the account.
    ApplyRules(String, String),
    DeleteSignature(String),
    /// The mail written signed with the signature of this file, or not.
    Sign(Option<String>),
    /// The file of the configuration closed, its changes lost.
    DropFile,
    RemoveAccount(String),
    Contact(ContactAction),
    DeleteContact(ContactId),
    /// The contacts of this file put in this book, in the place of its own or not.
    Import(std::path::PathBuf, String, bool),
    /// A mail to this recipient.
    WriteTo(String),
    /// A new tag for these mails, its place asked.
    NewTag(Vec<MailId>, String),
    /// In this account.
    CreateFolder(String, String),
    /// In this account, the folder and the name it shows.
    DeleteFolder(String, String, String),
    /// The colour of this tag.
    Color(String, Option<&'static str>),
    /// Those to choose from, under this title.
    Colors(String, Vec<(String, Command)>),
    Ask(Ask, String),
    Confirm(String, Box<Command>),
}

/// What a new folder is made for.
pub enum New { Tag(Vec<MailId>), Folder(String) }

impl New {
    pub fn made(&self, name: String) -> Command { match self { New::Tag(ids) => Command::Act(ids.clone(), Action::Tag(name, true)), New::Folder(account) => Command::CreateFolder(account.clone(), name) } }
    pub fn accounts(&self) -> Vec<&str> { match self { New::Tag(ids) => ids.iter().map(|i| i.account.as_str()).collect(), New::Folder(a) => vec![a] } }
}

/// What the line typed is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Attach, Image, Link, Import,
    /// Its name, in this account and this tag.
    Folder(String, Option<String>),
    /// The folder where to save this attachment of the mail, or all.
    SaveIn(MailId, Option<usize>),
}

/// A list, shortened by typing.
pub struct Choice {
    pub title: String,
    pub items: Vec<(String, Command)>,
    pub filter: Input,
    pub at: usize,
    /// For the tags: a name typed that is none of them makes one, put on these mails.
    pub new_tag: Option<(String, Vec<MailId>)>,
    /// The line in another colour: the only one that is not a tag.
    pub alone: Option<String>,
}

impl Choice {
    pub fn new(title: &str, items: Vec<(String, Command)>) -> Self { Self { title: title.into(), items, filter: Input::default(), at: 0, new_tag: None, alone: None } }

    pub fn found(&self) -> Vec<(String, Command)> {
        let typed = self.filter.value().trim();
        let wanted = fold(typed);
        let mut found: Vec<_> = self.items.iter().filter(|(label, _)| fold(label).contains(&wanted)).cloned().collect();
        let known = |c: &Command| matches!(c, Command::Act(_, Action::Tag(name, _)) if name == typed);
        if let Some((label, ids)) = &self.new_tag && !typed.is_empty() && !found.iter().any(|(_, c)| known(c)) {
            found.push((label.replace("{name}", typed), Command::NewTag(ids.clone(), typed.into())));
        }
        found
    }
}

pub enum Popup {
    Choose(Choice),
    Ask { title: String, ask: Ask, input: Input },
    Confirm { text: String, then: Command },
    Settings(Box<Panel>),
    /// The tab of the contacts has the keys; what it shows is in `App::cards`.
    Contacts,
}

impl Popup {
    pub fn ask(title: String, ask: Ask, text: &str) -> Self { Self::Ask { title, ask, input: Input::from(text) } }

    pub fn paste(&mut self, text: &str) {
        match self {
            Self::Choose(c) => { input::paste(&mut c.filter, text); c.at = 0; }
            Self::Ask { input, .. } => input::paste(input, text),
            Self::Settings(p) => p.paste(text),
            Self::Confirm { .. } | Self::Contacts => {}
        }
    }
}

impl App {
    pub fn popup_key(&mut self, key: &KeyEvent) {
        self.popup_keyed(key);
        self.keep_tab_open();
    }

    fn popup_keyed(&mut self, key: &KeyEvent) {
        let Some(popup) = self.popup.take() else { return };
        match popup {
            Popup::Settings(panel) => self.panel_key(panel, key),
            Popup::Contacts => { self.popup = Some(Popup::Contacts); self.contacts_key(key); }
            _ if key.code == KeyCode::Esc => {}
            Popup::Choose(mut c) => {
                let last = c.found().len().saturating_sub(1);
                match key.code {
                    KeyCode::Enter => { if let Some(command) = c.found().get(c.at).map(|(_, command)| command.clone()) { self.command(command); } return; }
                    KeyCode::Up => c.at = c.at.saturating_sub(1),
                    KeyCode::Down => c.at = (c.at + 1).min(last),
                    KeyCode::PageUp => c.at = c.at.saturating_sub(10),
                    KeyCode::PageDown => c.at = (c.at + 10).min(last),
                    _ => { input::press(&mut c.filter, key); c.at = 0; }
                }
                self.popup = Some(Popup::Choose(c));
            }
            Popup::Ask { title, ask, mut input } => {
                if key.code == KeyCode::Enter {
                    return match ask { Ask::SaveIn(id, one) => self.save_in(id, one, input.value()), Ask::Attach => self.attach(input.value()), Ask::Import => self.read_import(input.value()), Ask::Image => self.insert_image(input.value()), Ask::Link => if let Some(c) = &mut self.compose { c.editor.put_link(input.value()) }, Ask::Folder(account, inside) => self.name_folder(account, inside, input.value()) };
                }
                input::press(&mut input, key);
                self.popup = Some(Popup::Ask { title, ask, input });
            }
            Popup::Confirm { text, then } => {
                let typed = super::keys::typed(key).map(|c| c.to_lowercase().to_string());
                if typed.as_deref() == Some(self.texts.get("confirm_yes")) { self.command(then); }
                // Only a clear no closes it
                else if typed.as_deref() != Some("n") { self.popup = Some(Popup::Confirm { text, then }); }
            }
        }
    }

    pub fn command(&mut self, command: Command) {
        match command {
            Command::None => {}
            Command::App(a) => self.app_action(a),
            Command::Mail(a) => self.mail_action(a),
            Command::Compose(a) => self.compose_action(a),
            Command::Editor(a) => self.edit(a, &KeyEvent::from(KeyCode::Null)),
            Command::Act(ids, action) => self.act(ids, action),
            Command::DropFile => { self.status = Default::default(); self.leave_compose(); }
            Command::DeleteSignature(file) => self.delete_signature(&file),
            Command::Sign(file) => self.sign(file.as_deref()),
            Command::DeleteAllSpam(source) => self.delete_all_spam(&source),
            Command::EmptyTrash(source) => self.empty_trash(&source),
            Command::MarkAll(account, name, read) => self.mark_all(account, name, read),
            Command::ApplyRules(account, name) => self.apply_rules(account, name),
            Command::DeleteDraft(file) => {
                let deleted = self.engine.delete_draft(&file);
                self.ok(deleted);
                self.reload();
            }
            Command::Contact(a) => self.contact_action(a),
            Command::DeleteContact(id) => self.delete_contact(id),
            Command::Import(path, book, replace) => self.import(path, book, replace),
            Command::NewTag(ids, name) => self.place_folder(New::Tag(ids), &name),
            Command::CreateFolder(account, name) => self.job({ let name = name.clone(); move |e| e.create_folder(&account, &name) }, move |app, r| if app.ok(r).is_some() { app.refresh(); app.say_with("folder_created", &[("name", &name)]); }),
            Command::Color(tag, color) => self.color_tag(tag, color),
            Command::Colors(title, items) => self.popup = Some(Popup::Choose(Choice::new(&title, items))),
            Command::Rename(f) => { self.renaming = Some((f.clone(), Input::from(self.name_alone(&f)))); self.focus = Focus::Folders; }
            Command::Ask(ask, text) => self.popup = Some(Popup::ask(self.t("folder_name"), ask, &text)),
            Command::Confirm(text, then) => self.popup = Some(Popup::Confirm { text, then: *then }),
            Command::DeleteFolder(account, folder, name) => self.job(move |e| e.delete_folder(&account, &folder), move |app, r| { let done = app.ok(r); app.refresh(); if done.is_some() { app.say_with("folder_deleted", &[("name", &name)]); } }),
            Command::WriteTo(recipient) => self.write_mail_to(&recipient),
            Command::RemoveAccount(name) => {
                let removed = self.engine.remove_account(&name);
                self.ok(removed);
                let gone = |e: &Envelope| e.id.account == name;
                if self.reading.as_ref().is_some_and(|r| gone(&r.mail.envelope)) { self.reading = None; }
                self.tabs.forget(|k| !k.mail().is_some_and(gone));
                self.source = Default::default();
                self.refresh();
                self.open_settings();
            }
        }
    }

    /// The actions that work here, each with its shortcut; run when chosen.
    pub fn list_commands(&mut self) {
        let writing = self.writing_here();
        let mut items = vec![];
        if writing {
            items.extend(ComposeAction::ALL.iter().map(|a| (a.id(), Command::Compose(*a))));
            items.extend(EditorAction::ALL.iter().map(|a| (a.id(), Command::Editor(*a))));
        } else if self.in_contacts() {
            items.extend(ContactAction::ALL.iter().map(|a| (a.id(), Command::Contact(*a))));
        } else {
            // The terminal has no images, and the search is with the actions of everywhere
            items.extend(MailAction::ALL.iter().filter(|a| !matches!(a, MailAction::LoadImages | MailAction::Find)).map(|a| (a.id(), Command::Mail(*a))));
        }
        items.extend(AppAction::ALL.iter().map(|a| (a.id(), Command::App(*a))));
        let items = items.into_iter().map(|(id, c)| (self.with_shortcut(id), c)).collect();
        self.popup = Some(Popup::Choose(Choice::new(&self.t("action_command_list"), items)));
    }

    /// Every shortcut, by place.
    pub fn list_shortcuts(&mut self) {
        let places = Place::ALL.into_iter().filter(|p| *p != Place::Vi || self.kb.is_vi());
        let items = places.flat_map(|p| {
            let place = self.t(super::settings::place_label(p));
            p.actions().into_iter().filter(|id| !self.kb.of(id).is_empty()).map(|id| (format!("{place} · {}", self.with_shortcut(id)), Command::None)).collect::<Vec<_>>()
        }).collect();
        self.popup = Some(Popup::Choose(Choice::new(&self.t("action_show_shortcuts"), items)));
    }

    pub fn with_shortcut(&self, id: &str) -> String {
        let keys = self.kb.of(id).iter().map(|k| display(k)).collect::<Vec<_>>().join(", ");
        let label = self.t(&format!("action_{id}"));
        if keys.is_empty() { label } else { format!("{label}  [{keys}]") }
    }
}
