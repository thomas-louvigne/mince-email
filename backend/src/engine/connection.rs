//! The connections tried without keeping anything: each server of an account, and that of
//! the contacts.

use super::*;
use crate::carddav::Client;
use mince_core::account::Service;
use mince_core::contact::is_safe;

impl Engine {
    /// The password typed, or the one known of the account `was` when none is.
    pub(super) fn password_of(&self, was: Option<&str>, typed: &str) -> Result<String> {
        match (typed, was) { ("", Some(was)) => self.secrets.get(was), ("", None) => Err(Error::NoPassword), (p, _) => Ok(p.to_string()) }
    }

    /// Whether this server of `account` lets it in.
    pub fn test_account(&self, service: Service, was: Option<&str>, account: &Account, password: &str) -> Result<()> {
        account.server(service).check().map_err(Error::Config)?;
        let password = self.password_of(was, password)?;
        match service { Service::Imap => self.network.server(account, &password).map(|_| ()), Service::Smtp => self.network.check_sending(account, &password) }
    }

    /// Whether the server of the contacts lets its user in, and has an address book.
    pub fn test_contacts(&self, server: &CardServer, password: &str) -> Result<()> {
        if !server.is_set() { return Err(Error::Config("account_no_server")); }
        if !is_safe(&server.url) { return Err(Error::Config("error_contacts_not_encrypted")); }
        let password = if password.is_empty() { self.card_password(server)? } else { password.to_string() };
        if Client::new(&*self.network, server, &password).books(&server.url)?.is_empty() { Err(Error::Config("error_no_book")) } else { Ok(()) }
    }
}
