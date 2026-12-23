//! The mail accounts (`accounts.yaml`). Passwords are never here: they are in the
//! system's keyring.

use crate::mail::Envelope;
use serde::{Deserialize, Serialize};

/// How the connection to a server is encrypted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    /// Encrypted from the start.
    #[default]
    Tls,
    /// Encrypted after a first exchange in clear; refused when the server can't.
    StartTls,
    /// In clear: only for a server of this computer.
    None,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub security: Security,
}

impl Server {
    pub fn new(host: &str, port: u16, security: Security) -> Self { Self { host: host.into(), port, security } }

    /// Whether passwords may go through it: encrypted, or on this computer.
    pub fn is_safe(&self) -> bool {
        self.security != Security::None || matches!(self.host.as_str(), "localhost" | "127.0.0.1" | "::1")
    }

    /// Whether a connection can be tried.
    pub fn check(&self) -> Result<(), Wrong> {
        if self.host.trim().is_empty() || self.port == 0 { return Err("account_no_server"); }
        if self.is_safe() { Ok(()) } else { Err("account_not_encrypted") }
    }
}

/// A server of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service { Imap, Smtp }

impl Service {
    pub fn name(self) -> &'static str { match self { Self::Imap => "IMAP", Self::Smtp => "SMTP" } }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    /// Its name in the interface, unique.
    pub name: String,
    pub email: String,
    /// The name the mails sent are signed with.
    pub full_name: String,
    /// The login, when it is not the address.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub login: String,
    pub imap: Server,
    pub smtp: Server,
    /// The file of `signatures/` put under its mails; empty: the one of the settings.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signature: String,
    /// The server keeps a copy of the mails sent by itself (Gmail): none is added.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub server_keeps_sent: bool,
    /// The account its mails arrive in, by a redirection: this one only sends.
    /// Empty: it has its own inbox.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub inbox_of: String,
}

/// The colours of the themes given to the accounts, in their order.
pub const LINES: [&str; 6] = ["red", "link", "yellow", "green", "purple", "cyan"];

/// The place in `LINES` of the colour of the account `name`.
pub fn line(accounts: &[Account], name: &str) -> usize { accounts.iter().position(|a| a.name == name).unwrap_or(0) % LINES.len() }

/// The accounts with an inbox of their own.
pub fn mailboxes(accounts: &[Account]) -> impl Iterator<Item = &Account> { accounts.iter().filter(|a| !a.only_sends()) }

/// The name of the account that answers the mail `e`: of those whose mails arrive in
/// its inbox, the one it was written to or from.
pub fn answering(accounts: &[Account], e: &Envelope) -> String {
    let own = &e.id.account;
    let named = |a: &&Account| std::iter::once(&e.from).chain(&e.to).chain(&e.cc).any(|p| p.same(&a.email));
    accounts.iter().filter(|a| a.name == *own || a.inbox_of == *own).find(named).map_or(own, |a| &a.name).clone()
}

/// The servers of the providers known, else nothing.
fn provider(domain: &str) -> (&'static str, &'static str) {
    match domain {
        "gmail.com" | "googlemail.com" | "google.com" => ("imap.gmail.com", "smtp.gmail.com"),
        "fastmail.com" | "fastmail.fm" => ("imap.fastmail.com", "smtp.fastmail.com"),
        "ik.me" | "infomaniak.com" | "infomaniak.ch" => ("mail.infomaniak.com", "mail.infomaniak.com"),
        "ovh.net" | "ovh.com" => ("ssl0.ovh.net", "ssl0.ovh.net"),
        "orange.fr" | "wanadoo.fr" => ("imap.orange.fr", "smtp.orange.fr"),
        "free.fr" => ("imap.free.fr", "smtp.free.fr"),
        "laposte.net" => ("imap.laposte.net", "smtp.laposte.net"),
        "sfr.fr" => ("imap.sfr.fr", "smtp.sfr.fr"),
        "yahoo.com" | "yahoo.fr" => ("imap.mail.yahoo.com", "smtp.mail.yahoo.com"),
        "icloud.com" | "me.com" | "mac.com" => ("imap.mail.me.com", "smtp.mail.me.com"),
        "gmx.com" | "gmx.net" | "gmx.fr" => ("imap.gmx.com", "mail.gmx.com"),
        _ => ("", ""),
    }
}

/// What is wrong with an account, as the key of its text.
pub type Wrong = &'static str;

impl Account {
    pub fn login(&self) -> &str { if self.login.is_empty() { &self.email } else { &self.login } }

    pub fn only_sends(&self) -> bool { !self.inbox_of.is_empty() }

    /// The servers it has.
    pub fn services(&self) -> &'static [Service] { if self.only_sends() { &[Service::Smtp] } else { &[Service::Imap, Service::Smtp] } }

    /// Whether its connection can be tried by itself when `password` is typed:
    /// one is, and each of its servers has a host.
    pub fn can_try(&self, password: &str) -> bool { !password.is_empty() && self.services().iter().all(|&s| !self.server(s).host.trim().is_empty()) }

    /// What is told under its name once saved, its connection working, as the key
    /// of its text: its mails arrive, mails leave from it, or the changes are kept.
    pub fn ready_note(&self, new: bool) -> &'static str {
        if self.only_sends() { "account_ready_sends" } else if new { "account_ready_mails" } else { "account_ready_changed" }
    }

    pub fn server(&self, service: Service) -> &Server { match service { Service::Imap => &self.imap, Service::Smtp => &self.smtp } }

    /// Its address, and where its mails arrive when it is elsewhere.
    pub fn shown(&self) -> String { if self.only_sends() { format!("{} → {}", self.email, self.inbox_of) } else { self.email.clone() } }

    /// Whether its servers are those of a provider `guess` knows.
    pub fn is_known(&self) -> bool { self.email.rsplit_once('@').is_some_and(|(_, d)| !provider(&d.to_lowercase()).0.is_empty()) }

    /// What its provider wants that a password alone is not, as the key of its text.
    pub fn note(&self) -> Option<&'static str> {
        match self.imap.host.as_str() {
            "imap.gmail.com" | "imap.mail.yahoo.com" | "imap.mail.me.com" | "imap.fastmail.com" => Some("account_app_password"),
            "outlook.office365.com" | "imap-mail.outlook.com" => Some("account_microsoft"),
            _ => None,
        }
    }

    /// An account for `email`, its servers those of its provider when it is
    /// known, else the usual names.
    pub fn guess(email: &str) -> Self {
        let email = email.trim();
        let domain = email.rsplit_once('@').map_or("", |(_, d)| d).to_lowercase();
        let (imap, smtp) = provider(&domain);
        let or = |host: &str, usual: &str| if host.is_empty() { format!("{usual}.{domain}") } else { host.to_string() };
        // Apple only offers STARTTLS to send
        let smtp = if imap == "imap.mail.me.com" { Server::new(smtp, 587, Security::StartTls) } else { Server::new(&or(smtp, "smtp"), 465, Security::Tls) };
        Self {
            name: email.into(), email: email.into(), server_keeps_sent: imap == "imap.gmail.com",
            imap: Server::new(&or(imap, "imap"), 993, Security::Tls), smtp, ..Self::default()
        }
    }

    /// The first thing wrong with it, among the `others`.
    pub fn check(&self, others: &[Account]) -> Result<(), Wrong> {
        if self.name.trim().is_empty() { return Err("account_no_name"); }
        if others.iter().any(|o| o.name == self.name) { return Err("account_name_taken"); }
        if crate::mail::parse_addresses(&self.email).map_or(true, |a| a.len() != 1) { return Err("account_bad_email"); }
        if self.only_sends() {
            if !mailboxes(others).any(|o| o.name == self.inbox_of) { return Err("account_no_inbox"); }
            if others.iter().any(|o| o.inbox_of == self.name) { return Err("account_inbox_used"); }
        }
        self.services().iter().try_for_each(|s| self.server(*s).check())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_guessed() {
        let a = Account::guess(" me@gmail.com ");
        assert_eq!((a.imap.host.as_str(), a.imap.port, a.email.as_str(), a.server_keeps_sent), ("imap.gmail.com", 993, "me@gmail.com", true));
        let a = Account::guess("me@Example.org");
        assert_eq!((a.imap.host.as_str(), a.smtp.host.as_str(), a.smtp.port), ("imap.example.org", "smtp.example.org", 465));
        assert_eq!(Account::guess("me@icloud.com").smtp.security, Security::StartTls);
        assert_eq!(a.login(), "me@Example.org");
        assert_eq!(Account { login: "me".into(), ..a }.login(), "me");
    }

    #[test]
    fn what_providers_want() {
        assert!(Account::guess("me@Gmail.com").is_known() && !Account::guess("me@example.org").is_known() && !Account::default().is_known());
        assert_eq!((Account::guess("me@gmail.com").note(), Account::guess("me@free.fr").note()), (Some("account_app_password"), None));
        assert_eq!(Account { imap: Server::new("outlook.office365.com", 993, Security::Tls), ..Account::default() }.note(), Some("account_microsoft"));
    }

    #[test]
    fn tried_once_the_password_typed() {
        let a = Account::guess("me@example.org");
        assert!(a.can_try("secret") && !a.can_try(""));
        assert!(!Account { imap: Server::default(), ..a.clone() }.can_try("secret"));
        // One that only sends has no IMAP server to wait for
        assert!(Account { imap: Server::default(), inbox_of: "work".into(), ..a.clone() }.can_try("secret"));
        assert!(!Account { smtp: Server { host: " ".into(), ..a.smtp.clone() }, ..a }.can_try("secret"));
    }

    #[test]
    fn told_once_ready() {
        let a = Account::guess("me@example.org");
        assert_eq!((a.ready_note(true), a.ready_note(false)), ("account_ready_mails", "account_ready_changed"));
        assert_eq!(Account { inbox_of: "work".into(), ..a }.ready_note(true), "account_ready_sends");
    }

    #[test]
    fn checked() {
        let good = Account::guess("me@example.org");
        assert_eq!(good.check(&[]), Ok(()));
        assert_eq!(good.check(std::slice::from_ref(&good)), Err("account_name_taken"));
        let with = |f: fn(&mut Account)| { let mut a = Account::guess("me@example.org"); f(&mut a); a.check(&[]) };
        assert_eq!(with(|a| a.name = " ".into()), Err("account_no_name"));
        assert_eq!(with(|a| a.email = "me".into()), Err("account_bad_email"));
        assert_eq!(with(|a| a.imap.host.clear()), Err("account_no_server"));
        assert_eq!(with(|a| a.smtp.security = Security::None), Err("account_not_encrypted"));
        assert_eq!(with(|a| { a.smtp.security = Security::None; a.smtp.host = "localhost".into(); }), Ok(()));
    }

    #[test]
    fn accounts_that_only_send() {
        let home = Account { name: "home".into(), ..Account::guess("me@x.org") };
        let old = Account { name: "old".into(), inbox_of: "home".into(), imap: Server::default(), ..Account::guess("me@old.org") };
        assert_eq!((old.check(std::slice::from_ref(&home)), old.check(&[])), (Ok(()), Err("account_no_inbox")));
        // Neither one that has no inbox, nor one others arrive in
        assert_eq!(Account { name: "c".into(), inbox_of: "old".into(), ..old.clone() }.check(&[home.clone(), old.clone()]), Err("account_no_inbox"));
        let other = Account { name: "other".into(), ..home.clone() };
        assert_eq!(Account { inbox_of: "other".into(), ..home.clone() }.check(&[old.clone(), other]), Err("account_inbox_used"));
        let all = [home, old];
        assert_eq!(mailboxes(&all).map(|a| a.name.as_str()).collect::<Vec<_>>(), ["home"]);
        assert_eq!((all[0].shown(), all[1].shown()), ("me@x.org".into(), "me@old.org → home".into()));
        let to = |account: &str, email: &str| {
            let mut e = crate::testing::mail("x").envelope;
            e.id.account = account.into();
            e.to = vec![crate::mail::Address::new("", email)];
            answering(&all, &e)
        };
        assert_eq!((to("home", "Me@old.org"), to("home", "me@x.org"), to("home", "list@x.org"), to("work", "me@old.org")), ("old".into(), "home".into(), "home".into(), "work".into()));
    }

    #[test]
    fn missing_values_are_the_defaults() {
        let a: Account = serde_yaml_ng::from_str("name: x\nimap: {host: h, port: 143, security: starttls}").unwrap();
        assert_eq!((a.imap.security, a.smtp.security, a.login()), (Security::StartTls, Security::Tls, ""));
        assert!(!serde_yaml_ng::to_string(&a).unwrap().contains("login"));
    }
}
