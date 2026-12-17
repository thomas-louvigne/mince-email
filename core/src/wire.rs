//! What the program and its window tell each other.

use crate::account::Account;
use crate::compose::Draft;
use crate::i18n::Texts;
use crate::keybindings::Keybindings;
use crate::mail::{Envelope, Mail};
use crate::options::Own;
use crate::Settings;
use serde::{Deserialize, Serialize};

/// What is done to a mail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Seen(bool),
    Star(bool),
    /// To the trash; for good when it is already there.
    Delete,
    Archive,
    Move(String),
}

/// A draft of the synced folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved { pub file: String, pub draft: Draft }

/// Where the mails of the list come from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum Source {
    #[default]
    None,
    /// The inboxes of every account together.
    Inboxes,
    /// The mails starred, of every account.
    Starred,
    Drafts,
    Folder { account: String, name: String },
    Search(String),
}

impl Source {
    /// Whether it mixes the mails of several accounts.
    pub fn is_shared(&self) -> bool { matches!(self, Source::Inboxes | Source::Starred | Source::Search(_)) }
}

/// The account of an address, its servers found or guessed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub account: Account,
    /// Found, not guessed.
    pub sure: bool,
}

/// A file of the configuration the user may open in their own editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfigFile { Settings, Accounts, Keybindings, Theme }

/// A mail opened, with those of its conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opened { pub mail: Mail, pub thread: Vec<Envelope> }

/// What went wrong: the key of its text, and its `{detail}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Failure { pub key: String, pub detail: String }

/// What the background says, as the event `told`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Told {
    /// The mails shown may have changed.
    Changed,
    /// A synchronisation of this account starts, or ends.
    Syncing(String, bool),
    Failed(String, Failure),
    /// The window is asked to close: what is written is to be saved first.
    Closing,
}

/// All that the settings say, ready to use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub settings: Settings,
    pub accounts: Vec<Account>,
    pub texts: Texts,
    pub keybindings: Keybindings,
    /// The theme in use.
    pub theme: String,
    pub own: Own,
    /// What is wrong with the file of the settings.
    pub wrong: Option<String>,
}
