//! New versions of the program: what the `latest.json` of the last release says,
//! written by `scripts/changelog.py`.

use serde::{Deserialize, Serialize};

/// What Tauri's updater reads too (`plugins.updater.endpoints`).
pub const MANIFEST: &str = "https://github.com/thomas-louvigne/mince-email/releases/latest/download/latest.json";
/// Where the packages are, for those who install them by hand.
pub const RELEASES: &str = "https://github.com/thomas-louvigne/mince-email/releases/latest";

/// What changed in a version, for the users.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    pub version: String,
    pub date: Option<String>,
    #[serde(default)]
    pub en: Vec<String>,
    #[serde(default)]
    pub fr: Vec<String>,
}

impl Notes {
    /// `0.2.0 · 2026-12-18`
    pub fn title(&self) -> String { self.date.as_ref().map_or(self.version.clone(), |d| format!("{} · {d}", self.version)) }

    /// In this language, else in English.
    pub fn items(&self, language: &str) -> &[String] { if language == "fr" && !self.fr.is_empty() { &self.fr } else { &self.en } }
}

/// A newer version than the one that runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub version: String,
    pub current: String,
    /// What changed since the one that runs, the latest first.
    pub changes: Vec<Notes>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Manifest {
    version: String,
    #[serde(default)]
    changelog: Vec<Notes>,
}

impl Manifest {
    /// The version published, when it is newer than `current`.
    pub fn newer(self, current: &str) -> Option<Update> {
        let (from, to) = (numbers(current)?, numbers(&self.version)?);
        if to <= from { return None; }
        let mut changes = self.changelog;
        changes.retain(|n| numbers(&n.version).is_some_and(|v| v > from && v <= to));
        changes.sort_by_key(|n| std::cmp::Reverse(numbers(&n.version)));
        Some(Update { version: self.version, current: current.into(), changes })
    }
}

/// `1.2.3` as numbers, to be compared.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let all: Vec<u64> = version.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    all.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(version: &str, fr: &[&str]) -> Notes { Notes { version: version.into(), date: None, en: vec![format!("New in {version}")], fr: fr.iter().map(|s| s.to_string()).collect() } }

    #[test]
    fn what_changed_since_the_version_that_runs() {
        let manifest = Manifest { version: "0.10.0".into(), changelog: vec![notes("0.2.0", &[]), notes("0.10.0", &[]), notes("0.1.0", &[]), notes("odd", &[])] };
        let update = manifest.clone().newer("0.1.0").unwrap();
        assert_eq!(update.changes.iter().map(|n| n.version.as_str()).collect::<Vec<_>>(), ["0.10.0", "0.2.0"]);
        assert_eq!((update.version.as_str(), update.current.as_str()), ("0.10.0", "0.1.0"));
        for current in ["0.10.0", "0.11.0", "1.0.0", "?"] { assert_eq!(manifest.clone().newer(current), None, "{current}"); }
        assert_eq!(Manifest { version: "v1".into(), changelog: vec![] }.newer("0.1.0"), None);
    }

    #[test]
    fn notes_in_the_language_of_the_user() {
        let n = Notes { date: Some("2026-12-18".into()), ..notes("0.2.0", &["Neuf"]) };
        assert_eq!((n.title().as_str(), n.items("fr"), n.items("de")), ("0.2.0 · 2026-12-18", &["Neuf".to_string()][..], &["New in 0.2.0".to_string()][..]));
        assert_eq!((notes("0.2.0", &[]).title().as_str(), notes("0.2.0", &[]).items("fr")), ("0.2.0", &["New in 0.2.0".to_string()][..]));
    }
}
