//! What the backend, the terminal and the window share: editing org-mode and
//! Markdown, shortcuts, settings, mail texts. Pure functions, no I/O.

pub mod account;
pub mod compose;
pub mod csv;
pub mod drag;
pub mod edit;
pub mod editor;
pub mod export;
pub mod folders;
pub mod folding;
pub mod footnotes;
pub mod contact;
pub mod foreign;
pub mod format;
pub mod frontmatter;
pub mod hashtags;
pub mod highlight;
pub mod html;
pub mod i18n;
pub mod images;
pub mod keybindings;
pub mod layout;
pub mod line;
pub mod links;
pub mod list;
pub mod mail;
pub mod mailfile;
pub mod motion;
pub mod names;
pub mod options;
pub mod org;
pub mod preview;
pub mod query;
pub mod rules;
pub mod search;
pub mod settings;
pub mod phrases;
pub mod signature;
pub mod site;
pub mod table;
pub mod tags;
pub mod tabs;
pub mod theme;
pub mod threads;
pub mod todo;
pub mod update;
pub mod vcard;
pub mod wire;
#[cfg(test)]
mod testing;

pub use format::Format;
pub use layout::{Frame, Layout};
pub use settings::Settings;
