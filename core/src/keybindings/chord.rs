//! The keys pressed, followed through the chords (`ctrl+x ctrl+s`) to an action.

use super::{Keybindings, Place};

/// What a key does with the shortcuts.
#[derive(Debug, PartialEq)]
pub enum Resolution {
    /// The key (or the chord it ends) is the shortcut of this action.
    Action(Place, String),
    /// The first keys of a chord, as shown: waiting for the next one.
    Pending(String),
    /// A chord begun, the key after it matching nothing (or Escape).
    Aborted,
    /// Not a shortcut.
    None,
}

/// The keys of a chord pressed so far.
#[derive(Debug, Clone, Default)]
pub struct Chord(Vec<String>);

impl Chord {
    /// `key` pressed (written as a shortcut is), where the shortcuts of `places`
    /// work, the first ones first.
    pub fn step(&mut self, kb: &Keybindings, places: &[Place], key: &str) -> Resolution {
        let begun = !self.0.is_empty();
        if begun && key == "Escape" {
            self.0.clear();
            return Resolution::Aborted;
        }
        let find = |keys: &str| places.iter().find_map(|p| {
            kb.tables.table(*p).iter().find(|(_, b)| b.iter().any(|b| b == keys)).map(|(id, _)| Resolution::Action(*p, id.clone()))
        });
        let before = self.0.join(" ");
        self.0.push(key.to_string());
        let pressed = self.0.join(" ");
        // Emacs users keep Ctrl held through a chord (`C-x C-o` for `C-x o`)
        let held = key.strip_prefix("ctrl+").filter(|_| begun).map(|bare| format!("{before} {bare}"));
        if let Some(action) = find(&pressed).or_else(|| held.and_then(|h| find(&h))) {
            self.0.clear();
            return action;
        }
        let prefix = format!("{pressed} ");
        if places.iter().any(|p| kb.tables.table(*p).values().flatten().any(|b| b.starts_with(&prefix))) {
            return Resolution::Pending(display(&pressed));
        }
        self.0.clear();
        if begun { Resolution::Aborted } else { Resolution::None }
    }

    /// Whether a chord is begun.
    pub fn pending(&self) -> bool { !self.0.is_empty() }
}

/// A shortcut as shown: `ctrl+x ctrl+s` → `Ctrl+X Ctrl+S`, `shift+g` → `Shift+G`.
pub fn display(binding: &str) -> String {
    let part = |p: &str| match p {
        "ctrl" => "Ctrl".to_string(),
        "shift" => "Shift".to_string(),
        "alt" => "Alt".to_string(),
        "space" => "Space".to_string(),
        "ArrowLeft" => "←".to_string(),
        "ArrowRight" => "→".to_string(),
        "ArrowUp" => "↑".to_string(),
        "ArrowDown" => "↓".to_string(),
        p if p.chars().count() == 1 => p.to_uppercase(),
        p => p.to_string(),
    };
    binding.split(' ').map(|key| match key.strip_suffix("++") {
        Some(mods) => mods.split('+').map(part).chain(["+".into()]).collect::<Vec<_>>().join("+"),
        None if key == "+" => key.to_string(),
        None => key.split('+').map(part).collect::<Vec<_>>().join("+"),
    }).collect::<Vec<_>>().join(" ")
}
