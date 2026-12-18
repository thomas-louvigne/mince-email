//! The server of the contacts, set in a mail account of the settings.

use super::{Over, Panel, Tab};
use crate::tui::input::Fields;
use crate::tui::popup::Popup;
use crate::tui::state::App;
use mince_core::account::Account;
use mince_core::contact::CardServer;

/// Its address, its login and its password, in this account.
#[derive(Clone)]
pub struct ServerForm { pub account: Box<Account>, pub fields: Fields }

impl ServerForm {
    /// The server, its password.
    pub fn read(&self) -> (CardServer, String) { (CardServer::typed_in(&self.account, &self.fields.value(0), &self.fields.value(1)), self.fields.value(2)) }
}

impl App {
    /// The form of the server in the account `a`: none, the one it is set in, else the first.
    pub fn open_server_form(&mut self, a: Option<Account>) {
        let accounts = self.engine.accounts();
        let owner = self.settings.contacts.owner(&accounts).cloned();
        let Some(a) = a.or(owner.clone()).or_else(|| self.engine.mailboxes().into_iter().next()) else { return self.error_text("error_no_account", "") };
        let known = owner.as_ref().is_some_and(|o| o.name == a.name);
        let server = if known { self.settings.contacts.clone() } else { CardServer::proposed(&a) };
        if let Some(o) = owner.filter(|_| !known) { self.say_with("contacts_replace", &[("name", &o.name)]); }
        let fields = Fields::new(&[("contacts_url", &server.url), ("contacts_login", &server.login), (if known { "contacts_password_kept" } else { "contacts_password_mail" }, "")]);
        self.show_server_form(ServerForm { account: Box::new(a), fields });
    }

    fn show_server_form(&mut self, form: ServerForm) {
        let at = self.account_lines().iter().position(|(b, contacts)| *contacts && b.name == form.account.name).unwrap_or(0);
        self.open_settings();
        self.popup = Some(Popup::Settings(Box::new(Panel { tab: Tab::Accounts, at, over: Some(Over::Contacts(form)), ..Panel::default() })));
    }

    /// The server of the form tried in the background; the form comes back when it fails.
    pub fn save_server(&mut self, form: ServerForm) {
        let (server, password) = form.read();
        self.say("contacts_connecting");
        self.job(move |e| e.connect_contacts(server, &password), move |app, r| match r {
            Ok(count) if app.engine.settings().contacts.is_set() => app.contacts_here(count),
            Ok(_) => { app.load_settings(); app.load_contacts(); app.say("contacts_disconnected"); }
            Err(e) => { app.error(&e); app.show_server_form(form); }
        });
    }
}
