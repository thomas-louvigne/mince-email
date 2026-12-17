//! The passwords of the accounts, in the system's keyring.

use crate::{Error, Result};

pub trait Secrets: Send + Sync {
    fn get(&self, account: &str) -> Result<String>;
    fn set(&self, account: &str, password: &str) -> Result<()>;
    fn delete(&self, account: &str) -> Result<()>;
}

/// The keyring of the system (Secret Service, Keychain, Credential Manager).
pub struct Keyring;

fn entry(account: &str) -> Result<keyring::Entry> { keyring::Entry::new("mince-email", account).map_err(told) }

fn told(e: keyring::Error) -> Error {
    match e { keyring::Error::NoEntry => Error::NoPassword, e => Error::Keyring(e.to_string()) }
}

impl Secrets for Keyring {
    fn get(&self, account: &str) -> Result<String> { entry(account)?.get_password().map_err(told) }

    fn set(&self, account: &str, password: &str) -> Result<()> { entry(account)?.set_password(password).map_err(told) }

    fn delete(&self, account: &str) -> Result<()> {
        match entry(account)?.delete_credential().map_err(told) { Err(Error::NoPassword) => Ok(()), r => r }
    }
}
