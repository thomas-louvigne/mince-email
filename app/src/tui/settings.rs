//! The settings in the terminal: the accounts, the options, the shortcuts and
//! the frames, each in its tab. A change is kept at once.

use super::input::{self, Input};
use super::popup::{Command, Popup};
use super::rules::RuleForm;
use super::signatures::SignatureForm;
use super::state::App;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::account::{Account, Security};
use mince_core::keybindings::{display, AppAction, Place, Resolution, SLOTS};
use mince_core::layout::{Column, Move};
use mince_core::options::{self, Kind, Opt};
use mince_core::wire::ConfigFile;
use mince_core::Frame;

mod connection;
mod form;
mod server;
pub use connection::Tried;
pub use form::{Form, INBOX};
pub use server::ServerForm;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab { #[default] Accounts, Options, Shortcuts, Layout, Signatures, Rules }

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::Accounts, Tab::Options, Tab::Shortcuts, Tab::Layout, Tab::Signatures, Tab::Rules];

    /// The keys of its name and of its help.
    pub fn labels(self) -> (&'static str, &'static str) {
        match self {
            Tab::Accounts => ("settings_accounts", "accounts_help"), Tab::Options => ("settings_options", "options_help"),
            Tab::Shortcuts => ("settings_shortcuts", "shortcuts_help"), Tab::Layout => ("settings_layout", "layout_help"),
            Tab::Signatures => ("settings_signatures", "signatures_help"), Tab::Rules => ("settings_rules", "rules_help"),
        }
    }
}

/// What is open over the list of a tab.
pub enum Over {
    Account(Form),
    /// The server of the contacts.
    Contacts(ServerForm),
    Signature(SignatureForm),
    Rule(RuleForm),
    /// The rule of the cursor about to be deleted: the text of the file, what is asked.
    RuleGone(String, String),
    /// The value of an option typed.
    Value(&'static str, Input),
    /// The keys pressed for a new shortcut, in the place of the one of this number.
    Keys(Place, &'static str, usize, Vec<String>),
}

#[derive(Default)]
pub struct Panel { pub tab: Tab, pub at: usize, pub over: Option<Over>, /** The password is shown. */ pub seen: bool, pub tried: Tried }

impl Panel {
    pub fn paste(&mut self, text: &str) {
        self.tried.clear();
        match &mut self.over { Some(Over::Account(f)) => f.paste(text), Some(Over::Contacts(f)) => f.fields.paste(text), Some(Over::Signature(f)) => f.fields.paste(text), Some(Over::Rule(f)) => f.paste(text), Some(Over::Value(_, i)) => input::paste(i, text), _ => {} }
    }
}

pub fn place_label(p: Place) -> &'static str {
    match p { Place::App => "place_app", Place::Mail => "place_mail", Place::Contacts => "place_contacts", Place::Compose => "place_compose", Place::Editor => "place_editor", Place::Vi => "place_vi" }
}

impl App {
    fn options(&self) -> Vec<Opt> { options::all(&self.settings, &self.engine.own()) }

    /// The actions with their places, in the order shown.
    fn actions(&self) -> Vec<(Place, &'static str)> {
        Place::ALL.into_iter().filter(|p| *p != Place::Vi || self.kb.is_vi()).flat_map(|p| p.actions().into_iter().map(move |id| (p, id))).collect()
    }

    /// The accounts, each with an inbox followed by the line of its contacts (`true`).
    pub fn account_lines(&self) -> Vec<(Account, bool)> {
        self.engine.accounts().into_iter().flat_map(|a| { let contacts = (!a.only_sends()).then(|| (a.clone(), true)); std::iter::once((a, false)).chain(contacts) }).collect()
    }

    fn frames(&self) -> Vec<(Column, Frame)> {
        Column::ALL.into_iter().flat_map(|c| self.settings.layout.column(c).iter().map(move |f| (c, *f))).collect()
    }

    /// The lines of the tab: the name, the value.
    pub fn panel_lines(&self, tab: Tab) -> Vec<(String, String)> {
        match tab {
            Tab::Accounts => {
                let accounts = self.engine.accounts();
                let owner = self.settings.contacts.owner(&accounts);
                self.account_lines().into_iter().map(|(a, contacts)| {
                    if !contacts { return (a.name.clone(), a.shown()); }
                    let on = owner.is_some_and(|o| o.name == a.name);
                    (format!("  └ {}", self.t("contacts_section")), if on { self.settings.contacts.url.clone() } else { self.t(if self.settings.contacts.is_set() { "contacts_not_connected" } else { "contacts_not_connected_enter" }) })
                }).collect()
            }
            Tab::Signatures => self.signature_lines(),
            Tab::Rules => self.rule_lines(),
            Tab::Options => self.options().into_iter().map(|o| (self.t(&format!("option_{}", o.id)), self.value_shown(&o))).collect(),
            // The profile, then what it binds
            Tab::Shortcuts => [(self.t("option_keybindings"), self.profile_shown())].into_iter().chain(self.actions().into_iter().map(|(p, id)| {
                let keys: Vec<String> = self.kb.tables.table(p).get(id).into_iter().flatten().map(|k| display(k)).collect();
                (format!("{} · {}", self.t(place_label(p)), self.t(&format!("action_{id}"))), if keys.is_empty() { self.t("shortcut_none") } else { keys.join(", ") })
            })).collect(),
            Tab::Layout => self.frames().into_iter().map(|(c, f)| {
                let column = self.t(match c { Column::Left => "column_left", Column::Middle => "column_middle", Column::Right => "column_right" });
                (self.t(f.label()), if self.settings.layout.hidden.contains(&f) { format!("{column} ({})", self.t("hidden")) } else { column })
            }).collect(),
        }
    }

    fn profile_shown(&self) -> String {
        let name = &self.settings.keybindings;
        if mince_core::keybindings::PRESETS.contains(&name.as_str()) { self.t(&format!("profile_{name}")) } else { name.clone() }
    }

    fn value_shown(&self, o: &Opt) -> String {
        match (&o.kind, o.value.as_str()) {
            (Kind::Switch, v) => self.t(if v == "true" { "yes" } else { "no" }),
            (Kind::Choice(_), "") => self.t("of_system"),
            (_, v) => v.to_string(),
        }
    }

    pub fn panel_key(&mut self, mut panel: Box<Panel>, key: &KeyEvent) {
        if let Some(over) = panel.over.take() { return self.over_key(panel, over, key); }
        // In its place meanwhile: the tabs keep it
        self.popup = Some(Popup::Settings(panel));
        if self.tab_key(key) { return; }
        let Some(Popup::Settings(mut panel)) = self.popup.take() else { return };
        let last = self.panel_lines(panel.tab).len().saturating_sub(1);
        let tab = Tab::ALL.iter().position(|t| *t == panel.tab).unwrap_or(0);
        match key.code {
            KeyCode::Esc => return self.close_tab(),
            KeyCode::Tab => (panel.tab, panel.at) = (Tab::ALL[(tab + 1) % Tab::ALL.len()], 0),
            KeyCode::BackTab => (panel.tab, panel.at) = (Tab::ALL[(tab + Tab::ALL.len() - 1) % Tab::ALL.len()], 0),
            // On the frames, the arrows move them
            _ if panel.tab == Tab::Layout && self.layout_key(&mut panel, key) => {}
            KeyCode::Char('e') if panel.tab != Tab::Signatures => {
                let which = match panel.tab { Tab::Accounts => ConfigFile::Accounts, Tab::Shortcuts => ConfigFile::Keybindings, Tab::Rules => ConfigFile::Rules, _ => ConfigFile::Settings };
                self.popup = Some(Popup::Settings(panel));
                return self.edit_file(which);
            }
            KeyCode::Enter | KeyCode::Char(' ') if panel.tab == Tab::Options && let Some(Kind::File(which)) = self.options().get(panel.at).map(|o| o.kind.clone()) => {
                self.popup = Some(Popup::Settings(panel));
                return self.edit_file(which);
            }
            KeyCode::Up | KeyCode::Down if panel.tab == Tab::Rules && key.modifiers.contains(crossterm::event::KeyModifiers::SHIFT) => self.rules_key(&mut panel, key),
            KeyCode::Up => panel.at = panel.at.saturating_sub(1),
            KeyCode::Down => panel.at = (panel.at + 1).min(last),
            KeyCode::PageUp => panel.at = panel.at.saturating_sub(10),
            KeyCode::PageDown => panel.at = (panel.at + 10).min(last),
            _ => match panel.tab {
                Tab::Accounts => if self.accounts_key(&mut panel, key) { return; },
                Tab::Signatures => if self.signatures_key(&mut panel, key) { return; },
                Tab::Rules => self.rules_key(&mut panel, key),
                Tab::Options => self.options_key(&mut panel, key),
                Tab::Shortcuts => self.shortcuts_key(&mut panel, key),
                Tab::Layout => {}
            },
        }
        self.popup = Some(Popup::Settings(panel));
    }

    /// The shortcuts that work over the settings too: those of the tabs.
    fn tab_key(&mut self, key: &KeyEvent) -> bool {
        let Some(token) = super::keys::token(key) else { return false };
        match self.chord.step(&self.kb, &[Place::App], &token) {
            Resolution::Action(_, id) => match AppAction::from_id(&id) {
                Some(a @ (AppAction::Close | AppAction::OpenContacts | AppAction::Quit | AppAction::Compose | AppAction::NextTab | AppAction::PreviousTab)) => { self.app_action(a); true }
                _ => false,
            },
            Resolution::Pending(keys) => { self.status = (format!("{keys} …"), false); true }
            Resolution::Aborted => true,
            Resolution::None => false,
        }
    }

    /// True when the settings give way to a question.
    fn accounts_key(&mut self, panel: &mut Panel, key: &KeyEvent) -> bool {
        let line = self.account_lines().into_iter().nth(panel.at);
        let contacts = line.clone().filter(|(_, contacts)| *contacts).map(|(a, _)| a);
        let account = line.filter(|(_, contacts)| !contacts).map(|(a, _)| a);
        let inboxes = |was: &Option<Account>| self.engine.mailboxes().into_iter().map(|a| a.name).filter(|n| was.as_ref().is_none_or(|w| w.name != *n)).collect();
        match key.code {
            KeyCode::Enter if contacts.is_some() => { self.open_server_form(contacts); return true; }
            KeyCode::Char('a') => panel.over = Some(Over::Account(Form::new(None, inboxes(&None)))),
            KeyCode::Char('s') if !inboxes(&None).is_empty() => panel.over = Some(Over::Account(Form::sending(inboxes(&None)))),
            KeyCode::Enter => panel.over = Some(Over::Account({ let inboxes = inboxes(&account); Form::new(account, inboxes) })),
            KeyCode::Delete => if let Some(a) = account {
                self.popup = Some(Popup::Confirm { text: self.texts.with("account_remove", &[("name", &a.name)]), then: Command::RemoveAccount(a.name) });
                return true;
            },
            _ => {}
        }
        false
    }

    fn options_key(&mut self, panel: &mut Panel, key: &KeyEvent) {
        let Some(o) = self.options().into_iter().nth(panel.at) else { return };
        let forward = match key.code { KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right => true, KeyCode::Left => false, _ => return };
        match options::next(&o, forward) {
            Some(value) => self.set_option(o.id, &value),
            // Opened by Enter
            None if matches!(o.kind, Kind::File(_)) => {}
            None => panel.over = Some(Over::Value(o.id, Input::from(o.value.as_str()))),
        }
    }

    fn set_option(&mut self, id: &str, value: &str) {
        let mut s = self.settings.clone();
        if options::set(&mut s, id, value) { self.keep_settings(s); }
    }

    pub fn keep_settings(&mut self, s: mince_core::Settings) {
        let kept = self.engine.set_settings(s);
        if self.ok(kept).is_some() { self.load_settings(); self.fold(); }
    }

    fn layout_key(&mut self, panel: &mut Panel, key: &KeyEvent) -> bool {
        use crossterm::event::KeyModifiers as M;
        let Some((_, frame)) = self.frames().get(panel.at).copied() else { return false };
        let mut s = self.settings.clone();
        match key.code {
            KeyCode::Up if key.modifiers.contains(M::SHIFT) => s.layout.move_frame(frame, Move::Up),
            KeyCode::Down if key.modifiers.contains(M::SHIFT) => s.layout.move_frame(frame, Move::Down),
            KeyCode::Left => s.layout.move_frame(frame, Move::Before),
            KeyCode::Right => s.layout.move_frame(frame, Move::After),
            KeyCode::Char(' ') | KeyCode::Enter => s.layout.toggle(frame),
            _ => return false,
        }
        self.keep_settings(s);
        // The cursor stays on the frame moved
        panel.at = self.frames().iter().position(|(_, f)| *f == frame).unwrap_or(0);
        true
    }

    fn shortcuts_key(&mut self, panel: &mut Panel, key: &KeyEvent) {
        if panel.at == 0 {
            let profile = self.options().into_iter().find(|o| o.id == "keybindings");
            let forward = key.code != KeyCode::Left;
            if matches!(key.code, KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right | KeyCode::Left) && let Some(next) = profile.and_then(|o| options::next(&o, forward)) { self.set_option("keybindings", &next); }
            return;
        }
        let Some((place, id)) = self.actions().get(panel.at - 1).copied() else { return };
        match key.code {
            KeyCode::Enter => panel.over = Some(Over::Keys(place, id, 0, vec![])),
            KeyCode::Char('a') => panel.over = Some(Over::Keys(place, id, SLOTS - 1, vec![])),
            KeyCode::Delete | KeyCode::Backspace => self.bind(place, id, self.kb.tables.table(place).get(id).map_or(0, |k| k.len().saturating_sub(1)), ""),
            _ => {}
        }
    }

    /// The shortcut number `slot` of the action `id` made `keys`; none when empty.
    pub fn bind(&mut self, place: Place, id: &str, slot: usize, keys: &str) {
        let mut kb = self.kb.clone();
        kb.set_slot(place, id, slot, keys);
        if let Some(other) = kb.taken_by(id) { let other = self.t(&format!("action_{other}")); return self.error_text("shortcut_taken", &other); }
        let kept = self.engine.set_keybindings(&kb);
        if self.ok(kept).is_some() { self.load_settings(); }
    }

    fn over_key(&mut self, mut panel: Box<Panel>, over: Over, key: &KeyEvent) {
        if matches!(over, Over::Account(_) | Over::Contacts(_)) {
            match key.code {
                KeyCode::F(2 | 3) => {
                    panel.over = Some(over);
                    if key.code == KeyCode::F(2) { panel.seen = !panel.seen; } else { self.try_connections(&mut panel); }
                    self.popup = Some(Popup::Settings(panel));
                    return;
                }
                // What was said is no longer true
                KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete | KeyCode::Left | KeyCode::Right => panel.tried.clear(),
                _ => {}
            }
        }
        match over {
            Over::Keys(place, id, slot, mut keys) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter if !keys.is_empty() => self.bind(place, id, slot, &keys.join(" ")),
                _ => { keys.extend(super::keys::token(key)); panel.over = Some(Over::Keys(place, id, slot, keys)); }
            },
            Over::Value(id, mut input) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => self.set_option(id, input.value()),
                _ => { input::press(&mut input, key); panel.over = Some(Over::Value(id, input)); }
            },
            Over::Contacts(mut form) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter if form.fields.on_last() => self.save_server(form),
                _ => { form.fields.key(key); panel.over = Some(Over::Contacts(form)); }
            },
            Over::Signature(mut form) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter if form.fields.on_last() => panel.over = self.save_signature(form).map(Over::Signature),
                _ => { form.fields.key(key); panel.over = Some(Over::Signature(form)); }
            },
            Over::Rule(form) => panel.over = self.rule_key(form, key).map(Over::Rule),
            Over::RuleGone(text, _) => if key.code == KeyCode::Delete { self.delete_rule(&mut panel, &text); },
            Over::Account(mut form) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter if form.at + 1 == form.fields.len() => self.save_account(&form),
                _ => {
                    if let Some(email) = form.wants_servers(key) { self.find_servers(email); }
                    let tries = form.leaves_password(key);
                    form.key(key);
                    panel.over = Some(Over::Account(form));
                    if tries { self.try_connections(&mut panel); }
                }
            },
        }
        if panel.over.is_none() { panel.seen = false; panel.tried.clear(); }
        self.popup = Some(Popup::Settings(panel));
    }

    /// The servers of `email` looked for in the background, to fill the form still open.
    fn find_servers(&mut self, email: String) {
        let domain = email.rsplit_once('@').map(|(_, d)| d.to_string()).unwrap_or_default();
        self.say_with("account_searching", &[("domain", &domain)]);
        self.job(move |e| e.suggest(&email), |app, found| {
            let Some(Popup::Settings(panel)) = &mut app.popup else { return };
            let Some(Over::Account(form)) = &mut panel.over else { return };
            form.fill(&found.account);
            app.say(found.account.note().unwrap_or(if found.sure { "account_found" } else { "account_guessed" }));
        });
    }

    /// The account of the form tried and saved in the background; the form comes
    /// back when it fails.
    fn save_account(&mut self, form: &Form) {
        let (was, account, password) = form.read();
        let (new, name, form) = (was.is_none() && !account.only_sends(), account.name.clone(), form.clone());
        let ready = if was.is_some() { self.texts.with("account_changed", &[("name", &name)]) }
            else { format!("{} {}", self.texts.with("account_ready", &[("name", &name)]), self.texts.with(account.ready_note(), &[("email", &account.email)])) };
        self.say("account_checking");
        self.job(move |e| e.save_account(was.as_deref(), account, &password), move |app, r| match r {
            Ok(()) => {
                app.cheer(ready);
                app.refresh();
                app.engine.watch(&name);
                if new { app.job({ let name = name.clone(); move |e| e.find_contacts(Some(&name)) }, move |app, r| match r {
                    Ok(Some(count)) => app.contacts_here(count),
                    Ok(None) => {}
                    Err(_) => app.say_with("account_added_no_contacts", &[("name", &name)]),
                }); }
            }
            Err(e) => {
                app.error(&e);
                app.open_settings();
                app.popup = Some(Popup::Settings(Box::new(Panel { tab: Tab::Accounts, over: Some(Over::Account(form)), ..Panel::default() })));
            }
        });
    }
}

fn security_id(s: Security) -> &'static str { match s { Security::Tls => "tls", Security::StartTls => "starttls", Security::None => "none" } }

fn security_of(id: &str) -> Security { match id { "starttls" => Security::StartTls, "none" => Security::None, _ => Security::Tls } }

/// The account as the form shows it, field by field.
fn values(a: &Account) -> [String; 12] {
    [a.email.clone(), String::new(), a.login.clone(),
        a.imap.host.clone(), a.imap.port.to_string(), security_id(a.imap.security).into(),
        a.smtp.host.clone(), a.smtp.port.to_string(), security_id(a.smtp.security).into(),
        a.name.clone(), a.full_name.clone(), a.signature.clone()]
}
