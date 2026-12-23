//! The form of an account. The address given, the servers are guessed.

use super::{security_of, values};
use crate::tui::input::{self, Input};
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::account::{Account, Server};

/// The fields, by the key of their names: how to connect first, then the profile.
const FIELDS: [&str; 12] = ["account_email", "account_password", "account_login",
    "account_imap_host", "account_imap_port", "account_imap_security", "account_smtp_host", "account_smtp_port", "account_smtp_security",
    "account_name", "account_full_name", "account_signature"];
const EMAIL: usize = 0;
const PASSWORD: usize = 1;
/// The first fields of the servers, IMAP then SMTP: their host, port and security follow.
const IMAP: usize = 3;
const SMTP: usize = 6;
/// Where its mails arrive: after the others, when there is another inbox.
pub const INBOX: &str = "account_inbox_of";

#[derive(Clone)]
pub struct Form {
    /// The account changed; none for a new one.
    was: Option<Account>,
    /// The other accounts its mails may arrive in.
    inboxes: Vec<String>,
    pub fields: Vec<(&'static str, Input)>,
    pub at: usize,
}

impl Form {
    pub fn new(was: Option<Account>, inboxes: Vec<String>) -> Self {
        let shown = values(&was.clone().unwrap_or(Account { imap: Server { port: 993, ..Server::default() }, smtp: Server { port: 465, ..Server::default() }, ..Account::default() }));
        let mut fields: Vec<_> = FIELDS.into_iter().zip(shown.iter().map(|v| Input::from(v.as_str()))).collect();
        // A new account has no password to keep unchanged
        if was.is_none() { fields[PASSWORD].0 = "account_password_new"; }
        if !inboxes.is_empty() { fields.push((INBOX, Input::from(was.as_ref().map_or("", |a| a.inbox_of.as_str())))); }
        Self { was, inboxes, fields, at: 0 }
    }

    /// A new address that only sends: its mails arrive in the first of `inboxes`.
    pub fn sending(inboxes: Vec<String>) -> Self {
        let first = inboxes.first().cloned().unwrap_or_default();
        let mut form = Self::new(None, inboxes);
        if let Some((_, f)) = form.fields.iter_mut().find(|(key, _)| *key == INBOX) { *f = Input::from(first); }
        form
    }

    /// The field `i` as it is drawn: not the password.
    pub fn shown(&self, i: usize) -> Input {
        let field = &self.fields[i].1;
        if i == PASSWORD { Input::new("•".repeat(field.value().chars().count())).with_cursor(field.cursor()) } else { field.clone() }
    }

    pub fn paste(&mut self, text: &str) { input::paste(&mut self.fields[self.at].1, text); }

    /// What the field may hold, when it is a choice.
    fn choices(&self) -> Option<Vec<&str>> {
        match self.fields[self.at].0 {
            INBOX => Some(std::iter::once("").chain(self.inboxes.iter().map(String::as_str)).collect()),
            key => key.ends_with("_security").then(|| vec!["tls", "starttls", "none"]),
        }
    }

    pub fn key(&mut self, key: &KeyEvent) {
        let last = self.fields.len() - 1;
        match key.code {
            KeyCode::Enter | KeyCode::Down | KeyCode::Tab => self.at = (self.at + 1).min(last),
            KeyCode::Up | KeyCode::BackTab => self.at = self.at.saturating_sub(1),
            _ => match self.choices() {
                Some(all) => if matches!(key.code, KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right) {
                    let next = all.iter().position(|c| *c == self.fields[self.at].1.value()).map_or(0, |i| (i + 1) % all.len());
                    let next = Input::from(all[next]);
                    self.fields[self.at].1 = next;
                },
                None => input::press(&mut self.fields[self.at].1, key),
            },
        }
    }

    /// The address just typed for a new account, when `key` leaves its field: its
    /// servers are to be looked for.
    pub fn wants_servers(&self, key: &KeyEvent) -> Option<String> {
        let email = self.fields[EMAIL].1.value();
        let leaves = matches!(key.code, KeyCode::Enter | KeyCode::Down | KeyCode::Tab);
        (leaves && self.at == EMAIL && self.was.is_none() && email.contains('@') && self.servers_empty()).then(|| email.trim().to_string())
    }

    /// Whether `key` leaves the password typed, the servers known: the connection
    /// is then tried by itself.
    pub fn leaves_password(&self, key: &KeyEvent) -> bool {
        let leaves = matches!(key.code, KeyCode::Enter | KeyCode::Down | KeyCode::Tab | KeyCode::Up | KeyCode::BackTab);
        leaves && self.at == PASSWORD && { let (_, account, password) = self.read(); account.can_try(&password) }
    }

    fn servers_empty(&self) -> bool { [IMAP, SMTP].iter().all(|&i| self.fields[i].1.value().is_empty()) }

    /// The fields still empty filled with `account`, found for the address.
    pub fn fill(&mut self, account: &Account) {
        let servers_empty = self.servers_empty();
        for (i, value) in values(account).iter().enumerate().skip(1) {
            if self.fields[i].1.value().is_empty() || ((IMAP..SMTP + 3).contains(&i) && servers_empty) { self.fields[i].1 = Input::from(value.as_str()); }
        }
    }

    /// The name of the account changed, the account, its password.
    pub fn read(&self) -> (Option<String>, Account, String) {
        let t = |i: usize| self.fields[i].1.value().trim().to_string();
        let server = |i: usize| Server { host: t(i), port: t(i + 1).parse().unwrap_or(0), security: security_of(&t(i + 2)) };
        let base = self.was.clone().unwrap_or_else(|| Account::guess(&t(EMAIL)));
        let inbox_of = self.fields.iter().find(|(key, _)| *key == INBOX).map_or(String::new(), |(_, f)| f.value().to_string());
        let account = Account { inbox_of, email: t(EMAIL), login: t(2), imap: server(IMAP), smtp: server(SMTP), name: t(9), full_name: t(10), signature: t(11), ..base };
        // A password may begin or end with a space
        (self.was.as_ref().map(|a| a.name.clone()), account, self.fields[PASSWORD].1.value().to_string())
    }
}
