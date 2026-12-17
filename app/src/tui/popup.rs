//! What opens over the screen: a list to choose from, a question, the settings.

use super::input::{self, Input};
use super::settings::Panel;
use super::state::App;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::wire::Action;
use mince_core::keybindings::{display, AppAction, ComposeAction, EditorAction, MailAction, Place};
use mince_core::mail::{Envelope, MailId};
use mince_core::names::fold;

/// What a line chosen, or a yes, does.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    None,
    App(AppAction),
    Mail(MailAction),
    Compose(ComposeAction),
    Editor(EditorAction),
    Move(MailId, String),
    Delete(MailId),
    DeleteDraft(String),
    RemoveAccount(String),
}

/// What the line typed is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask { Search, Attach, Link }

/// A list, shortened by typing.
pub struct Choice {
    pub title: String,
    items: Vec<(String, Command)>,
    pub filter: Input,
    pub at: usize,
}

impl Choice {
    pub fn new(title: &str, items: Vec<(String, Command)>) -> Self { Self { title: title.into(), items, filter: Input::default(), at: 0 } }

    pub fn found(&self) -> Vec<&(String, Command)> {
        let wanted = fold(self.filter.value());
        self.items.iter().filter(|(label, _)| fold(label).contains(&wanted)).collect()
    }
}

pub enum Popup {
    Choose(Choice),
    Ask { title: String, ask: Ask, input: Input },
    Confirm { text: String, then: Command },
    Settings(Box<Panel>),
}

impl Popup {
    pub fn ask(title: String, ask: Ask, text: &str) -> Self { Self::Ask { title, ask, input: Input::from(text) } }

    pub fn paste(&mut self, text: &str) {
        match self {
            Self::Choose(c) => { input::paste(&mut c.filter, text); c.at = 0; }
            Self::Ask { input, .. } => input::paste(input, text),
            Self::Settings(p) => p.paste(text),
            Self::Confirm { .. } => {}
        }
    }
}

impl App {
    pub fn popup_key(&mut self, key: &KeyEvent) {
        self.popup_keyed(key);
        self.keep_settings_open();
    }

    fn popup_keyed(&mut self, key: &KeyEvent) {
        let Some(popup) = self.popup.take() else { return };
        match popup {
            Popup::Settings(panel) => self.panel_key(panel, key),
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
                    return match ask { Ask::Search => self.search(input.value()), Ask::Attach => self.attach(input.value()), Ask::Link => self.link(input.value()) };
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
            Command::Move(id, to) => self.act(id, Action::Move(to)),
            Command::Delete(id) => self.act(id, Action::Delete),
            Command::DeleteDraft(file) => {
                let deleted = self.engine.delete_draft(&file);
                self.ok(deleted);
                self.reload();
            }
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
        } else {
            // The terminal has no images
            items.extend(MailAction::ALL.iter().filter(|a| **a != MailAction::LoadImages).map(|a| (a.id(), Command::Mail(*a))));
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

    fn with_shortcut(&self, id: &str) -> String {
        let keys = self.kb.of(id).iter().map(|k| display(k)).collect::<Vec<_>>().join(", ");
        let label = self.t(&format!("action_{id}"));
        if keys.is_empty() { label } else { format!("{label}  [{keys}]") }
    }
}
