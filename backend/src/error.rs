//! What can go wrong, told to the user by the texts of the interface.

use mince_core::compose::Problem;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The server refused the login or the password.
    Login(String),
    /// No password is kept for the account.
    NoPassword,
    Network(String),
    /// The server refused a command.
    Server(String),
    Storage(String),
    Keyring(String),
    Draft(Problem),
    /// The mail, the account or the folder is no longer there.
    NotFound,
    /// Something of the configuration, by the key of its text.
    Config(&'static str),
}

impl Error {
    /// The key of its text, and what it says in place of `{detail}`.
    pub fn text(&self) -> (&'static str, &str) {
        match self {
            Self::Login(d) => ("error_login", d),
            Self::NoPassword => ("error_no_password", ""),
            Self::Network(d) => ("error_network", d),
            Self::Server(d) => ("error_server", d),
            Self::Storage(d) => ("error_storage", d),
            Self::Keyring(d) => ("error_keyring", d),
            Self::Draft(Problem::NoRecipient) => ("error_no_recipient", ""),
            Self::Draft(Problem::BadAddress(a)) => ("error_bad_address", a),
            Self::NotFound => ("error_not_found", ""),
            Self::Config(key) => (key, ""),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (key, detail) = self.text();
        write!(f, "{}", mince_core::i18n::Texts::default().with(key, &[("detail", detail)]))
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error { fn from(e: rusqlite::Error) -> Self { Self::Storage(e.to_string()) } }
impl From<std::io::Error> for Error { fn from(e: std::io::Error) -> Self { Self::Storage(e.to_string()) } }
impl From<Problem> for Error { fn from(p: Problem) -> Self { Self::Draft(p) } }

impl From<imap::Error> for Error {
    fn from(e: imap::Error) -> Self {
        match e {
            imap::Error::No(_) | imap::Error::Bad(_) | imap::Error::Bye(_) => Self::Server(e.to_string()),
            e => Self::Network(e.to_string()),
        }
    }
}

#[cfg(test)]
#[test]
fn every_error_has_a_text() {
    let d = || "why".to_string();
    for e in [Error::Login(d()), Error::NoPassword, Error::Network(d()), Error::Server(d()), Error::Storage(d()), Error::Keyring(d()),
        Error::Draft(Problem::NoRecipient), Error::Draft(Problem::BadAddress(d())), Error::NotFound, Error::Config("account_no_name")] {
        let shown = e.to_string();
        assert!(shown != e.text().0 && shown.contains(e.text().1), "{shown}");
    }
    assert!(matches!(Error::from(rusqlite::Error::InvalidQuery), Error::Storage(_)));
    assert!(matches!(Error::from(std::io::Error::other("x")), Error::Storage(_)));
    assert!(matches!(Error::from(imap::Error::ConnectionLost), Error::Network(_)));
}
