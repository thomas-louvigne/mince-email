//! The mail accounts (`accounts.yaml`). Passwords are never here: they are in the
//! system's keyring.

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
    /// The file of `signatures/` put under its mails.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signature: String,
    /// The server keeps a copy of the mails sent by itself (Gmail): none is added.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub server_keeps_sent: bool,
}

/// The colours of the themes given to the accounts, in their order.
pub const LINES: [&str; 6] = ["red", "link", "yellow", "green", "purple", "cyan"];

/// The place in `LINES` of the colour of the account `name`.
pub fn line(accounts: &[Account], name: &str) -> usize { accounts.iter().position(|a| a.name == name).unwrap_or(0) % LINES.len() }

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
        for s in [&self.imap, &self.smtp] {
            if s.host.trim().is_empty() || s.port == 0 { return Err("account_no_server"); }
            if !s.is_safe() { return Err("account_not_encrypted"); }
        }
        Ok(())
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
    fn missing_values_are_the_defaults() {
        let a: Account = serde_yaml_ng::from_str("name: x\nimap: {host: h, port: 143, security: starttls}").unwrap();
        assert_eq!((a.imap.security, a.smtp.security, a.login()), (Security::StartTls, Security::Tls, ""));
        assert!(!serde_yaml_ng::to_string(&a).unwrap().contains("login"));
    }
}
