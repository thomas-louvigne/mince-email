//! The settings, their files changed in the program or by hand, and the accounts:
//! added, renamed, removed with what they leave.

use super::*;
use mince_core::i18n::Texts;
use mince_core::phrases::{self, Phrases};

impl Engine {
    // Settings and accounts

    /// The names of the files of the user's, and of the browsers installed.
    pub fn own(&self) -> Own {
        Own { themes: self.files.names("themes"), keybindings: self.files.names("keybindings"), languages: self.files.names("languages"), browsers: crate::browser::names() }
    }

    /// The shortcuts changed, in the profile of the user's in use: one is made
    /// from a built-in profile.
    pub fn set_keybindings(&self, kb: &Keybindings) -> Result<()> {
        self.files.sound()?;
        let mut s = self.settings();
        if PRESETS.contains(&s.keybindings.as_str()) { s.keybindings = OWN.into(); }
        self.files.save_keybindings(&s.keybindings, kb)?;
        self.set_settings(s)
    }

    /// The theme changed, in a file of the user's as the shortcuts are.
    pub fn set_theme(&self, css: &str) -> Result<()> {
        self.files.sound()?;
        let mut s = self.settings();
        if THEMES.contains(&s.theme.as_str()) { s.theme = OWN.into(); }
        self.files.save_theme(&s.theme, css)?;
        self.set_settings(s)
    }

    pub fn settings(&self) -> Settings { self.settings.read().unwrap_or_else(PoisonError::into_inner).clone() }

    pub fn set_settings(&self, mut s: Settings) -> Result<()> {
        s.fit();
        self.files.sound()?;
        self.files.save_settings(&s)?;
        *self.settings.write().unwrap_or_else(PoisonError::into_inner) = s;
        Ok(())
    }

    /// The file `which`, made when there is none, to be changed by hand. A built-in
    /// profile or theme does not change: one of the user's is made from it (`theme`:
    /// the colours in use).
    pub fn file_to_edit(&self, which: ConfigFile, theme: &str) -> Result<PathBuf> {
        match which {
            // One that is there may have been changed by hand, or be opened to be repaired
            ConfigFile::Settings => if read(&self.file(which))?.trim().is_empty() { self.files.save_settings(&self.settings())?; },
            ConfigFile::Accounts => if read(&self.file(which))?.trim().is_empty() { self.files.save_accounts(&self.accounts())?; },
            ConfigFile::Keybindings => if PRESETS.contains(&self.settings().keybindings.as_str()) { self.set_keybindings(&self.files.keybindings(&self.settings().keybindings))?; },
            ConfigFile::Theme => if THEMES.contains(&self.settings().theme.as_str()) { self.set_theme(theme)?; },
            ConfigFile::Rules => if !self.file(which).exists() { write(&self.file(which), self.texts().get("rules_template"))?; },
            ConfigFile::InboxPhrases | ConfigFile::SpamPhrases => if !self.file(which).exists() { write(&self.file(which), &phrases::built_in(&self.texts(), which))?; },
        }
        Ok(self.file(which))
    }

    /// Where the file `which` in use is.
    pub(super) fn file(&self, which: ConfigFile) -> PathBuf {
        let (dir, s) = (&self.files.0, self.settings());
        match which {
            ConfigFile::Settings => dir.join("settings.yaml"),
            ConfigFile::Accounts => dir.join("accounts.yaml"),
            ConfigFile::Keybindings => dir.join("keybindings").join(format!("{}.yaml", s.keybindings)),
            ConfigFile::Theme => dir.join("themes").join(format!("{}.css", s.theme)),
            ConfigFile::Rules => self.synced().0.join("rules.yaml"),
            ConfigFile::InboxPhrases => self.synced().0.join("phrases/inbox.txt"),
            ConfigFile::SpamPhrases => self.synced().0.join("phrases/spam.txt"),
        }
    }

    fn texts(&self) -> Texts { self.files.texts(&self.settings().language) }

    /// What an empty inbox and an empty folder of spam say.
    pub fn phrases(&self) -> Phrases { Phrases::read(&self.texts(), |which| std::fs::read_to_string(self.file(which)).ok()) }

    /// The name and the text of the file `which`, to be changed in the program.
    pub fn read_file(&self, which: ConfigFile, theme: &str) -> Result<(String, String)> {
        let path = self.file_to_edit(which, theme)?;
        Ok((path.file_name().unwrap_or_default().to_string_lossy().into(), read(&path)?))
    }

    /// The file `which`, that held `was`, made `text`, and read again: the accounts
    /// followed again when it changed something. One that can't be read is not written, nor is
    /// any while another has to be repaired.
    pub fn save_file(self: &Arc<Self>, which: ConfigFile, was: &str, text: &str) -> Result<()> {
        Files::check(which, text)?;
        let path = self.file(which);
        // Changed in the settings meanwhile, or another profile is in use
        if read(&path)? != was { return Err(Error::Config("error_file_changed")); }
        let broken = self.files.sound().err();
        let repaired = Files::check(which, was).is_err();
        if let Some(e) = broken.filter(|_| !repaired) { return Err(e); }
        write(&path, text)?;
        // The other one is still to be repaired: both are read then
        if repaired && self.files.sound().is_err() { return Ok(()); }
        self.reload().map(drop)
    }

    /// The files read again, changed by hand meanwhile; one that can't be read
    /// is told and changes nothing. Whether anything did.
    pub fn reload(self: &Arc<Self>) -> Result<bool> {
        let changed = self.read_again()?;
        if changed { for a in self.accounts() { self.watch(&a.name); } }
        Ok(changed)
    }

    /// The same, the accounts not followed again.
    pub(super) fn read_again(&self) -> Result<bool> {
        let (settings, accounts) = self.files.sound()?;
        let was = self.accounts();
        let same = settings == self.settings() && accounts == was;
        *self.settings.write().unwrap_or_else(PoisonError::into_inner) = settings;
        *self.accounts.write().unwrap_or_else(PoisonError::into_inner) = accounts.clone();
        // Without the file, perhaps moved for a moment, nobody took the accounts out
        let taken_out = self.file(ConfigFile::Accounts).exists();
        for gone in was.iter().filter(|a| !accounts.iter().any(|b| b.name == a.name)) {
            let renamed = accounts.iter().find(|b| !was.iter().any(|a| a.name == b.name) && **b == Account { name: b.name.clone(), ..gone.clone() });
            let done = match renamed {
                Some(to) => self.follow_name(&gone.name, &to.name),
                None if taken_out => self.forget_account(&gone.name),
                None => self.store.remove_account(&gone.name),
            };
            // The file is read all the same
            if let Err(e) = done { self.tell(Event::Failed(gone.name.clone(), e)); }
        }
        Ok(!same)
    }

    /// The account `was` named `name` by hand: its password and its contacts follow, its mails are downloaded again.
    pub(super) fn follow_name(&self, was: &str, name: &str) -> Result<()> {
        self.store.remove_account(was)?;
        match self.secrets.get(was) { Ok(p) => self.secrets.set(name, &p)?, Err(Error::NoPassword) => {} Err(e) => return Err(e) }
        self.contacts_follow(was, name)?;
        self.secrets.delete(was)
    }

    pub(super) fn contacts_follow(&self, was: &str, name: &str) -> Result<()> {
        let mut s = self.settings();
        if s.contacts.account != was || was == name { return Ok(()); }
        s.contacts.account = name.into();
        self.set_settings(s)
    }

    /// What is kept of an account taken out: its mails, its password, and the contacts set in it.
    pub(super) fn forget_account(&self, name: &str) -> Result<()> {
        self.store.remove_account(name)?;
        if self.settings().contacts.account == name { self.connect_contacts(CardServer::default(), "")?; }
        self.secrets.delete(name)
    }

    pub fn accounts(&self) -> Vec<Account> { self.accounts.read().unwrap_or_else(PoisonError::into_inner).clone() }

    /// The accounts with an inbox of their own.
    pub fn mailboxes(&self) -> Vec<Account> { mailboxes(&self.accounts()).cloned().collect() }

    pub(super) fn account(&self, name: &str) -> Result<Account> { self.accounts().into_iter().find(|a| a.name == name).ok_or(Error::NotFound) }

    /// The account of `email`, its servers looked for.
    pub fn suggest(&self, email: &str) -> Suggestion { crate::discover::suggest(&*self.network, email) }

    /// An account added, or changed when `was` names one. The connection is
    /// tried first. An empty password keeps the one known.
    pub fn save_account(&self, was: Option<&str>, account: Account, password: &str) -> Result<()> {
        self.files.sound()?;
        let mut all = self.accounts();
        let at = all.iter().position(|a| Some(a.name.as_str()) == was).unwrap_or(all.len());
        all.retain(|a| Some(a.name.as_str()) != was);
        // Renamed: the accounts whose mails arrive here follow
        if let Some(was) = was { for a in all.iter_mut().filter(|a| a.inbox_of == was) { a.inbox_of.clone_from(&account.name); } }
        account.check(&all).map_err(Error::Config)?;
        let password = self.password_of(was, password)?;
        if account.only_sends() { self.network.check_sending(&account, &password)?; } else { self.network.server(&account, &password)?; }
        self.secrets.set(&account.name, &password)?;
        // Another mailbox, or another name: its mails are downloaded again
        if let Some(old) = was.and_then(|w| self.account(w).ok()) && (&old.name, &old.imap, old.login(), &old.inbox_of) != (&account.name, &account.imap, account.login(), &account.inbox_of) {
            self.store.remove_account(&old.name)?;
            if old.name != account.name { self.secrets.delete(&old.name)?; }
        }
        if let Some(was) = was { self.contacts_follow(was, &account.name)?; }
        // At the same place: its colour comes from it
        all.insert(at, account);
        self.set_accounts(all)
    }

    /// The account out of the program; its mails stay on its server.
    pub fn remove_account(&self, name: &str) -> Result<()> {
        self.files.sound()?;
        let mut all = self.accounts();
        if all.iter().any(|a| a.inbox_of == name) { return Err(Error::Config("account_inbox_used")); }
        all.retain(|a| a.name != name);
        self.set_accounts(all)?;
        self.forget_account(name)
    }

    pub(super) fn set_accounts(&self, all: Vec<Account>) -> Result<()> {
        self.files.save_accounts(&all)?;
        *self.accounts.write().unwrap_or_else(PoisonError::into_inner) = all;
        self.tell(Event::Changed);
        Ok(())
    }
}
