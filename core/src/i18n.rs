//! The texts of the interface. Each language is a YAML file of `key: text`:
//! English and French are built in, others are read from the user's `languages/`
//! folder. A text missing from a language is shown in English.

use std::collections::HashMap;

const ENGLISH: &str = include_str!("i18n/en.yaml");
const FRENCH: &str = include_str!("i18n/fr.yaml");

/// The languages built in: their code and their name in themselves.
pub const LANGUAGES: &[(&str, &str)] = &[("en", "English"), ("fr", "Français")];

/// The texts of a language.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Texts {
    english: HashMap<String, String>,
    own: HashMap<String, String>,
}

impl Default for Texts {
    fn default() -> Self { Self::built_in("en") }
}

impl Texts {
    /// A built-in language; English when there is none such.
    pub fn built_in(code: &str) -> Self {
        Self { english: parse(ENGLISH).unwrap_or_default(), own: if code == "fr" { parse(FRENCH).unwrap_or_default() } else { HashMap::new() } }
    }

    /// A language of the user's, from its file.
    pub fn from_file(yaml: &str) -> Result<Self, String> {
        Ok(Self { own: parse(yaml)?, ..Self::built_in("en") })
    }

    /// The text of `key`; the key itself when it has none, to be noticed.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.own.get(key).or_else(|| self.english.get(key)).map_or(key, String::as_str)
    }

    /// The text of `key` with each `{name}` replaced by its value.
    pub fn with(&self, key: &str, values: &[(&str, &str)]) -> String {
        values.iter().fold(self.get(key).to_string(), |s, (name, value)| s.replace(&format!("{{{name}}}"), value))
    }
}

fn parse(yaml: &str) -> Result<HashMap<String, String>, String> { serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string()) }

/// The language of `setting`, else the one of the system (`fr_FR.UTF-8`), else English.
pub fn language<'a>(setting: &'a str, system: &'a str) -> &'a str {
    if !setting.is_empty() { return setting; }
    let code = system.split(['_', '-', '.']).next().unwrap_or_default();
    if LANGUAGES.iter().any(|(c, _)| *c == code) { code } else { "en" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keybindings::Place;
    use crate::layout::Frame;

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found: Vec<&str> = text.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n)).collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn both_languages_have_the_same_texts() {
        let (en, fr) = (parse(ENGLISH).unwrap(), parse(FRENCH).unwrap());
        for (key, text) in &en {
            let french = fr.get(key).unwrap_or_else(|| panic!("{key} is not translated"));
            assert_eq!(placeholders(text), placeholders(french), "{key}");
        }
        assert_eq!(fr.keys().find(|k| !en.contains_key(*k)), None);
    }

    #[test]
    fn no_text_is_written_twice() {
        for yaml in [ENGLISH, FRENCH] {
            let mut seen = std::collections::HashSet::new();
            for key in yaml.lines().filter(|l| !l.starts_with([' ', '#'])).filter_map(|l| l.split_once(':').map(|(k, _)| k)) { assert!(seen.insert(key), "{key}"); }
        }
    }

    #[test]
    fn every_action_and_frame_has_a_name() {
        let t = Texts::default();
        for id in Place::ALL.into_iter().flat_map(Place::actions) {
            let key = format!("action_{id}");
            assert_ne!(t.get(&key), key);
        }
        for f in Frame::ALL { assert_ne!(t.get(f.label()), f.label()); }
    }

    #[test]
    fn texts_found() {
        let fr = Texts::built_in("fr");
        assert_eq!(fr.get("action_reply"), "Répondre");
        assert_eq!(fr.get("no_such_text"), "no_such_text");
        assert_eq!(fr.with("quote_intro", &[("date", "lundi"), ("from", "Ann")]), "Le lundi, Ann a écrit :");
        // A language of the user's: English where it says nothing
        let de = Texts::from_file("action_reply: Antworten").unwrap();
        assert_eq!((de.get("action_reply"), de.get("action_forward")), ("Antworten", "Forward"));
        assert!(Texts::from_file("[").is_err());
    }

    #[test]
    fn the_language_of_the_system() {
        assert_eq!(language("", "fr_FR.UTF-8"), "fr");
        assert_eq!(language("", "ja_JP"), "en");
        assert_eq!(language("de", "fr_FR"), "de");
    }
}
