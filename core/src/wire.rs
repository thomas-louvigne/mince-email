//! What the program and its window tell each other.

use crate::account::Account;
use crate::compose::Draft;
use crate::i18n::Texts;
use crate::keybindings::Keybindings;
use crate::mail::{Envelope, Mail, MailId};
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
    /// Out of the spam, back to the inbox; the server is told it was wrong.
    NotSpam,
    /// To the spam folder, the server told.
    Spam,
    /// A tag put, or taken away: the mail is also in the folder of this name, or no longer.
    Tag(String, bool),
}

impl Action {
    /// Whether the mail leaves the folder where it is.
    pub fn takes_away(&self) -> bool { matches!(self, Action::Delete | Action::Archive | Action::Move(_) | Action::NotSpam | Action::Spam) }

    /// The key of the text that says it is done to `count` mails; none when it is seen at once.
    pub fn told(&self, count: usize) -> Option<String> {
        let name = match self { Action::Seen(_) | Action::Star(_) => return None, Action::Delete => "delete", Action::Archive => "archive", Action::Move(_) => "move", Action::NotSpam => "not_spam", Action::Spam => "spam", Action::Tag(_, true) => "tag", Action::Tag(_, false) => "untag" };
        Some(format!("done_{name}_{}", if count > 1 { "many" } else { "one" }))
    }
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

/// A file of the configuration the user may change as text; the rules and the phrases are in the synced folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfigFile { Settings, Accounts, Keybindings, Theme, Rules, InboxPhrases, SpamPhrases }

impl ConfigFile {
    /// Written in YAML; a theme is CSS, the phrases are text.
    pub fn is_yaml(self) -> bool { matches!(self, Self::Settings | Self::Accounts | Self::Keybindings | Self::Rules) }
}

/// A mail opened, with those of its conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opened { pub mail: Mail, pub thread: Vec<Envelope> }

/// The last action undone: the key of what to say, and the mails that are as before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Undone { pub key: String, pub mails: Vec<MailId> }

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
    /// The contacts may have changed.
    Contacts,
    /// How many cards of an import are written or taken away, out of how many.
    Importing(usize, usize),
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
    pub signatures: Vec<crate::signature::Signature>,
    pub phrases: crate::phrases::Phrases,
    /// What is wrong with the file of the settings.
    pub wrong: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_told_of_an_action_has_a_text() {
        for a in [Action::Delete, Action::Archive, Action::Move("X".into()), Action::Tag("X".into(), true), Action::Tag("X".into(), false)] {
            for n in [1, 3] { let key = a.told(n).unwrap(); assert_ne!(Texts::default().get(&key), key); }
        }
        assert_eq!(Action::Seen(true).told(1), None);
        assert!(Action::Archive.takes_away() && !Action::Star(true).takes_away());
    }
}
