//! What Mince Email does with mails, without an interface: the servers (IMAP,
//! SMTP), the cache of this computer, the synced folder, the configuration.

pub mod browser;
pub mod carddav;
pub mod config;
pub mod discover;
pub mod engine;
pub mod error;
pub mod folder;
mod forwarded;
pub mod html;
pub mod parse;
pub mod preview;
pub mod secrets;
mod sender;
pub mod server;
pub mod smtp;
pub mod store;
pub mod sync;

pub use engine::{Engine, Event};
pub use error::{Error, Result};

#[cfg(any(test, feature = "testing"))]
pub mod testing;
