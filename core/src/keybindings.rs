//! Keyboard shortcuts: the built-in profiles (classic, emacs, vi) and the user's
//! own, which are files holding only what they change of a built-in one.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod actions;
mod chord;
mod presets;
pub use actions::*;
pub use chord::{display, Chord, Resolution};

/// An action's id to its shortcuts (`ctrl+x ctrl+s`: one key after the other).
pub type Bindings = BTreeMap<String, Vec<String>>;

/// The built-in profiles; the first one is the default.
pub const PRESETS: &[&str] = &["classic", "emacs", "vi"];

/// How many shortcuts the settings offer for an action; a file may give more.
pub const SLOTS: usize = 2;

/// The shortcuts of each place of the interface. Those of `app` work everywhere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tables {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub app: Bindings,
    /// The list of the mails and the mail read.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mail: Bindings,
    /// The mail being written, on top of the editor's.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub compose: Bindings,
    /// The tab of the contacts.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub contacts: Bindings,
    /// The editor (in the vi profile: its insert mode).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub editor: Bindings,
    /// The normal and visual modes of vi.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub vi: Bindings,
}

/// One of the tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place { App, Mail, Contacts, Compose, Editor, Vi }

impl Place {
    pub const ALL: [Place; 6] = [Place::App, Place::Mail, Place::Contacts, Place::Compose, Place::Editor, Place::Vi];

    /// The places whose shortcuts work together, the first ones first: on the
    /// mails, while writing, while writing in vi's normal mode, and on the contacts.
    pub const TOGETHER: [&'static [Place]; 4] = [
        &[Place::Mail, Place::App],
        &[Place::Editor, Place::Compose, Place::App],
        &[Place::Vi, Place::Compose, Place::App],
        &[Place::Contacts, Place::App],
    ];

    /// The ids of the actions of this table.
    pub fn actions(self) -> Vec<&'static str> {
        match self {
            Place::App => AppAction::ALL.iter().map(|a| a.id()).collect(),
            Place::Mail => MailAction::ALL.iter().map(|a| a.id()).collect(),
            Place::Contacts => ContactAction::ALL.iter().map(|a| a.id()).collect(),
            Place::Compose => ComposeAction::ALL.iter().map(|a| a.id()).collect(),
            Place::Editor => EditorAction::ALL.iter().map(|a| a.id()).collect(),
            Place::Vi => ViAction::ALL.iter().map(|a| a.id()).collect(),
        }
    }
}

impl Tables {
    pub fn table(&self, place: Place) -> &Bindings {
        match place {
            Place::Contacts => &self.contacts,
            Place::App => &self.app, Place::Mail => &self.mail, Place::Compose => &self.compose,
            Place::Editor => &self.editor, Place::Vi => &self.vi,
        }
    }

    pub fn table_mut(&mut self, place: Place) -> &mut Bindings {
        match place {
            Place::Contacts => &mut self.contacts,
            Place::App => &mut self.app, Place::Mail => &mut self.mail, Place::Compose => &mut self.compose,
            Place::Editor => &mut self.editor, Place::Vi => &mut self.vi,
        }
    }
}

/// `keybindings/<name>.yaml`: what a profile of the user's changes of `base`.
/// An action with an empty list has no shortcut.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileFile {
    pub base: String,
    #[serde(flatten)]
    pub changes: Tables,
}

/// The shortcuts in effect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keybindings {
    /// The built-in profile they come from.
    pub base: String,
    pub tables: Tables,
}

impl Default for Keybindings {
    fn default() -> Self { Self::preset(PRESETS[0]) }
}

impl Keybindings {
    /// The built-in profile `name` (the default one when there is none such).
    pub fn preset(name: &str) -> Self {
        let base = PRESETS.iter().find(|p| **p == name).unwrap_or(&PRESETS[0]).to_string();
        Self { tables: presets::tables(&base), base }
    }

    pub fn from_profile(file: &ProfileFile) -> Self {
        let mut kb = Self::preset(&file.base);
        for place in Place::ALL {
            for (id, keys) in file.changes.table(place) {
                kb.tables.table_mut(place).insert(id.clone(), keys.iter().map(|k| canonical(k)).collect());
            }
        }
        kb
    }

    /// The file holding these shortcuts: only what differs from the built-in profile.
    pub fn to_profile(&self) -> ProfileFile {
        let base = Self::preset(&self.base);
        let mut changes = Tables::default();
        for place in Place::ALL {
            let was = base.tables.table(place);
            *changes.table_mut(place) = self.tables.table(place).iter()
                .filter(|(id, keys)| was.get(*id).map_or(!keys.is_empty(), |w| w != *keys))
                .map(|(id, keys)| (id.clone(), keys.clone())).collect();
        }
        ProfileFile { base: self.base.clone(), changes }
    }

    /// The shortcut number `slot` of the action `id` made `keys`, or taken away when they are empty.
    pub fn set_slot(&mut self, place: Place, id: &str, slot: usize, keys: &str) {
        let all = self.tables.table_mut(place).entry(id.into()).or_default();
        match all.get_mut(slot) { Some(k) => *k = keys.into(), None => all.push(keys.into()) }
        let mut seen: Vec<String> = vec![];
        all.retain(|k| { let keep = !k.is_empty() && !seen.contains(k); seen.push(k.clone()); keep });
    }

    /// Another action that has a shortcut of `id` where both work, by its name.
    pub fn taken_by(&self, id: &str) -> Option<String> {
        self.conflicts().into_iter().find_map(|(_, ids)| ids.iter().any(|i| i == id).then(|| ids.into_iter().find(|i| i != id)).flatten())
    }

    /// Whether the editor has vi's modes.
    pub fn is_vi(&self) -> bool { self.base == "vi" }

    /// The shortcuts of the action `id`, wherever it works.
    pub fn of(&self, id: &str) -> &[String] {
        Place::ALL.iter().find_map(|p| self.tables.table(*p).get(id)).map_or(&[], Vec::as_slice)
    }

    /// The shortcuts given to several actions of the same place, or beginning the
    /// chord of another one (which could never be completed): each with the
    /// actions' ids.
    pub fn conflicts(&self) -> Vec<(String, Vec<String>)> {
        let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for places in Place::TOGETHER {
            let bound: Vec<(&String, &String)> = places.iter().rev()
                .flat_map(|p| self.tables.table(*p)).flat_map(|(id, keys)| keys.iter().map(move |k| (id, k))).collect();
            for (id, key) in &bound {
                for (other, other_key) in bound.iter().filter(|(o, _)| o != id) {
                    if other_key == key || other_key.starts_with(&format!("{key} ")) {
                        let ids = found.entry(key.to_string()).or_default();
                        for i in [id, other] { if !ids.contains(i) { ids.push(i.to_string()); } }
                    }
                }
            }
        }
        found.into_iter().collect()
    }
}

/// A shortcut with the modifiers of each key in the order key presses are
/// written in (`ctrl+shift+alt+key`), the only one they are matched with.
pub fn canonical(binding: &str) -> String {
    binding.split_whitespace().map(|combo| {
        // The key itself may be "+" (`ctrl++`)
        let (mods, key) = match combo.strip_suffix("++") {
            Some(mods) => (mods, "+"),
            None => combo.rsplit_once('+').filter(|(_, k)| !k.is_empty()).unwrap_or(("", combo)),
        };
        let mods: Vec<&str> = mods.split('+').collect();
        let mut out: Vec<&str> = ["ctrl", "shift", "alt"].into_iter().filter(|m| mods.contains(m)).collect();
        out.push(key);
        out.join("+")
    }).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
