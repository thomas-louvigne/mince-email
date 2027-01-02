//! The configuration files: `settings.yaml`, `accounts.yaml`, the profiles of
//! `keybindings/`, the `themes/` and `languages/` of the user.

use crate::{Error, Result};
use mince_core::account::Account;
use mince_core::i18n::{language, Texts};
use mince_core::keybindings::{Keybindings, ProfileFile, PRESETS};
use mince_core::rules;
use mince_core::wire::ConfigFile;
use mince_core::Settings;
use std::path::{Path, PathBuf};

/// Where everything is.
#[derive(Debug, Clone)]
pub struct Paths {
    /// The configuration files.
    pub config: PathBuf,
    /// The cache of this computer.
    pub cache: PathBuf,
    /// The synced folder, when the settings name none.
    pub folder: PathBuf,
    /// Where attachments are saved, when no other folder was chosen.
    pub downloads: PathBuf,
}

impl Paths {
    /// The folders of the system for this program.
    pub fn of_system() -> Option<Self> {
        Some(Self {
            config: dirs::config_dir()?.join("mince-email"),
            cache: dirs::cache_dir()?.join("mince-email"),
            folder: dirs::document_dir().or_else(dirs::home_dir)?.join("Mails"),
            downloads: dirs::download_dir().or_else(dirs::home_dir)?,
        })
    }

    /// The synced folder: that of the settings (`~` is the home folder), else the usual one.
    pub fn synced(&self, settings: &Settings) -> PathBuf {
        typed(&settings.folder).unwrap_or_else(|| self.folder.clone())
    }

    /// The folder proposed for the attachments: that of the settings while it is there, else the downloads.
    pub fn saving(&self, settings: &Settings) -> PathBuf {
        typed(&settings.downloads).filter(|d| d.is_dir()).unwrap_or_else(|| self.downloads.clone())
    }
}

/// A folder typed by hand, where `~` is the home folder; none for an empty one.
pub fn typed(folder: &str) -> Option<PathBuf> {
    let folder = folder.trim();
    if folder.is_empty() { return None; }
    Some(match (if folder == "~" { Some("") } else { folder.strip_prefix("~/") }, dirs::home_dir()) { (Some(rest), Some(home)) => home.join(rest), _ => PathBuf::from(folder) })
}

/// The configuration files of a folder.
#[derive(Debug, Clone)]
pub struct Files(pub PathBuf);

impl Files {
    /// The settings, and what is wrong with their file.
    pub fn settings(&self) -> (Settings, Option<String>) {
        match read(&self.0.join("settings.yaml")) { Ok(text) => Settings::read(&text), Err(e) => (Settings::default(), Some(e.to_string())) }
    }

    /// The settings and the accounts, when both files can be read: else nothing is written over them.
    pub fn sound(&self) -> Result<(Settings, Vec<Account>)> {
        match self.settings() { (s, None) => Ok((s, self.accounts()?)), (_, Some(wrong)) => Err(Error::Storage(format!("settings.yaml : {wrong}"))) }
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> { write(&self.0.join("settings.yaml"), &s.write().map_err(Error::Storage)?) }

    /// The accounts. A file that can't be read is an error: an empty list
    /// saved over it would lose them.
    pub fn accounts(&self) -> Result<Vec<Account>> {
        let text = read(&self.0.join("accounts.yaml"))?;
        if text.trim().is_empty() { return Ok(vec![]); }
        serde_yaml_ng::from_str(&text).map_err(|e| Error::Storage(format!("accounts.yaml : {e}")))
    }

    pub fn save_accounts(&self, accounts: &[Account]) -> Result<()> { write(&self.0.join("accounts.yaml"), &yaml(accounts)?) }

    /// What is wrong with `text` as the file `which`. An empty one is the defaults.
    pub fn check(which: ConfigFile, text: &str) -> Result<()> {
        if text.trim().is_empty() { return Ok(()); }
        let wrong = match which {
            ConfigFile::Settings => Settings::read(text).1,
            ConfigFile::Accounts => serde_yaml_ng::from_str::<Vec<Account>>(text).err().map(|e| e.to_string()),
            ConfigFile::Keybindings => serde_yaml_ng::from_str::<ProfileFile>(text).err().map(|e| e.to_string()),
            ConfigFile::Rules => rules::read(text).err(),
            ConfigFile::Theme | ConfigFile::InboxPhrases | ConfigFile::SpamPhrases => None,
        };
        wrong.map_or(Ok(()), |w| Err(Error::Storage(w)))
    }

    /// The shortcuts of the profile `name`: built-in, or a file of `keybindings/`.
    pub fn keybindings(&self, name: &str) -> Keybindings {
        if PRESETS.contains(&name) { return Keybindings::preset(name); }
        let file = self.named("keybindings", name, "yaml").and_then(|p| read(&p).ok()).and_then(|t| serde_yaml_ng::from_str::<ProfileFile>(&t).ok());
        file.map_or_else(Keybindings::default, |f| Keybindings::from_profile(&f))
    }

    /// The profile `name` of the user's saved, unless its file can't be read; the built-in ones do not change.
    pub fn save_keybindings(&self, name: &str, kb: &Keybindings) -> Result<()> {
        let path = self.named("keybindings", name, "yaml").filter(|_| !PRESETS.contains(&name)).ok_or(Error::Config("error_profile_name"))?;
        Self::check(ConfigFile::Keybindings, &read(&path)?)?;
        write(&path, &yaml(&kb.to_profile())?)
    }

    /// The names of the files of the user's in `folder` (`keybindings`, `themes`, `languages`).
    pub fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join(folder)).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "yaml" || e == "css")).filter_map(|p| Some(p.file_stem()?.to_str()?.to_string())).collect();
        names.sort();
        names
    }

    /// The theme `name` of the user's.
    pub fn theme(&self, name: &str) -> Option<String> { self.named("themes", name, "css").and_then(|p| read(&p).ok()).filter(|t| !t.is_empty()) }

    pub fn save_theme(&self, name: &str, css: &str) -> Result<()> { write(&self.named("themes", name, "css").ok_or(Error::Config("error_profile_name"))?, css) }

    /// The texts of the language of the settings, else of the system.
    pub fn texts(&self, setting: &str) -> Texts {
        let system = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty())).unwrap_or_default();
        let code = language(setting, &system);
        let own = self.named("languages", code, "yaml").and_then(|p| read(&p).ok()).filter(|t| !t.is_empty());
        own.and_then(|t| Texts::from_file(&t).ok()).unwrap_or_else(|| Texts::built_in(code))
    }

    /// A file of `folder`; `None` for a name that would lead out of it.
    fn named(&self, folder: &str, name: &str, ext: &str) -> Option<PathBuf> {
        let plain = !name.trim().is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', '\0', ':']);
        plain.then(|| self.0.join(folder).join(format!("{name}.{ext}")))
    }
}

fn yaml<T: serde::Serialize + ?Sized>(value: &T) -> Result<String> { serde_yaml_ng::to_string(value).map_err(|e| Error::Storage(e.to_string())) }

/// The text of a file, empty when there is none.
pub fn read(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(Error::Storage(format!("{} : {e}", path.display()))),
    }
}

/// `text` written whole or not at all: a crash midway leaves the file as it was.
pub fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    std::fs::write(&part, text)?;
    Ok(std::fs::rename(&part, path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> (tempfile::TempDir, Files) { let d = tempfile::tempdir().unwrap(); let f = Files(d.path().join("c")); (d, f) }

    #[test]
    fn settings_and_accounts_saved() {
        let (_d, f) = files();
        assert_eq!((f.settings(), f.accounts().unwrap()), ((Settings::default(), None), vec![]));
        let s = Settings { recent_days: 3, ..Settings::default() };
        f.save_settings(&s).unwrap();
        f.save_accounts(&[Account::guess("a@b.c")]).unwrap();
        assert_eq!((f.settings().0, f.accounts().unwrap()[0].email.as_str()), (s, "a@b.c"));
        std::fs::write(f.0.join("accounts.yaml"), "- [").unwrap();
        assert!(matches!(f.accounts(), Err(Error::Storage(_))));
    }

    #[test]
    fn profiles_of_the_user() {
        let (_d, f) = files();
        let mut kb = Keybindings::preset("vi");
        kb.tables.mail.insert("reply".into(), vec!["x".into()]);
        f.save_keybindings("mine", &kb).unwrap();
        assert_eq!(f.keybindings("mine"), kb);
        assert_eq!(f.names("keybindings"), ["mine"]);
        assert_eq!(f.keybindings("gone"), Keybindings::default());
        // One with a mistake is left to be repaired
        write(&f.0.join("keybindings/mine.yaml"), "app: 3").unwrap();
        assert!(f.save_keybindings("mine", &kb).is_err() && read(&f.0.join("keybindings/mine.yaml")).unwrap() == "app: 3");
        for bad in ["vi", "../x", "", ".x", "a/b"] { assert_eq!(f.save_keybindings(bad, &kb), Err(Error::Config("error_profile_name")), "{bad}"); }
    }

    #[test]
    fn themes_and_languages_of_the_user() {
        let (_d, f) = files();
        f.save_theme("sea", ":root { --bg: #012; }").unwrap();
        assert!(f.theme("sea").unwrap().contains("--bg") && f.theme("gone").is_none());
        write(&f.0.join("languages/de.yaml"), "action_reply: Antworten").unwrap();
        assert_eq!(f.texts("de").get("action_reply"), "Antworten");
        assert_eq!(f.texts("fr").get("action_reply"), "Répondre");
    }

    #[test]
    fn the_synced_folder() {
        let p = Paths { config: "/c".into(), cache: "/k".into(), folder: "/d/Mails".into(), downloads: "/t".into() };
        let at = |folder: &str| p.synced(&Settings { folder: folder.into(), ..Settings::default() });
        assert_eq!((at(" "), at("/x")), (PathBuf::from("/d/Mails"), PathBuf::from("/x")));
        assert!(!at("~/x").starts_with("~"));
    }
}
