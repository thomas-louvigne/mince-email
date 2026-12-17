//! The form of an account. The address given, the servers are guessed.

use super::{security_of, values};
use crate::tui::input::{self, Input};
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::account::{Account, Server};

/// The fields, by the key of their names.
const FIELDS: [&str; 12] = ["account_email", "account_name", "account_full_name", "account_login", "account_password", "account_signature",
    "account_imap_host", "account_imap_port", "account_imap_security", "account_smtp_host", "account_smtp_port", "account_smtp_security"];
const EMAIL: usize = 0;
const PASSWORD: usize = 4;

#[derive(Clone)]
pub struct Form {
    /// The account changed; none for a new one.
    was: Option<Account>,
    pub fields: Vec<(&'static str, Input)>,
    pub at: usize,
}

impl Form {
    pub fn new(was: Option<Account>) -> Self {
        let shown = values(&was.clone().unwrap_or(Account { imap: Server { port: 993, ..Server::default() }, smtp: Server { port: 465, ..Server::default() }, ..Account::default() }));
        Self { was, fields: FIELDS.into_iter().zip(shown.iter().map(|v| Input::from(v.as_str()))).collect(), at: 0 }
    }

    /// The field `i` as it is drawn: not the password.
    pub fn shown(&self, i: usize) -> Input {
        let field = &self.fields[i].1;
        if i == PASSWORD { Input::new("•".repeat(field.value().chars().count())).with_cursor(field.cursor()) } else { field.clone() }
    }

    pub fn paste(&mut self, text: &str) { input::paste(&mut self.fields[self.at].1, text); }

    fn is_choice(&self) -> bool { self.fields[self.at].0.ends_with("_security") }

    pub fn key(&mut self, key: &KeyEvent) {
        let last = self.fields.len() - 1;
        match key.code {
            KeyCode::Enter | KeyCode::Down | KeyCode::Tab => self.at = (self.at + 1).min(last),
            KeyCode::Up | KeyCode::BackTab => self.at = self.at.saturating_sub(1),
            _ if self.is_choice() => {
                let next = match self.fields[self.at].1.value() { "tls" => "starttls", "starttls" => "none", _ => "tls" };
                if matches!(key.code, KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right) { self.fields[self.at].1 = Input::from(next); }
            }
            _ => input::press(&mut self.fields[self.at].1, key),
        }
    }

    /// The address just typed for a new account, when `key` leaves its field: its
    /// servers are to be looked for.
    pub fn wants_servers(&self, key: &KeyEvent) -> Option<String> {
        let email = self.fields[EMAIL].1.value();
        let leaves = matches!(key.code, KeyCode::Enter | KeyCode::Down | KeyCode::Tab);
        (leaves && self.at == EMAIL && self.was.is_none() && email.contains('@') && self.servers_empty()).then(|| email.trim().to_string())
    }

    fn servers_empty(&self) -> bool { [6, 9].iter().all(|&i| self.fields[i].1.value().is_empty()) }

    /// The fields still empty filled with `account`, found for the address.
    pub fn fill(&mut self, account: &Account) {
        let servers_empty = self.servers_empty();
        for (i, value) in values(account).iter().enumerate().skip(1) {
            if self.fields[i].1.value().is_empty() || (i >= 6 && servers_empty) { self.fields[i].1 = Input::from(value.as_str()); }
        }
    }

    /// The name of the account changed, the account, its password.
    pub fn read(&self) -> (Option<String>, Account, String) {
        let t = |i: usize| self.fields[i].1.value().trim().to_string();
        let server = |i: usize| Server { host: t(i), port: t(i + 1).parse().unwrap_or(0), security: security_of(&t(i + 2)) };
        let base = self.was.clone().unwrap_or_else(|| Account::guess(&t(EMAIL)));
        let account = Account { email: t(0), name: t(1), full_name: t(2), login: t(3), signature: t(5), imap: server(6), smtp: server(9), ..base };
        // A password may begin or end with a space
        (self.was.as_ref().map(|a| a.name.clone()), account, self.fields[PASSWORD].1.value().to_string())
    }
}
