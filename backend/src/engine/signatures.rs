//! The signatures of the synced folder: made, changed, the one by default.

use super::*;

impl Engine {
    pub fn signatures(&self) -> Vec<Signature> { self.synced().signatures() }

    /// What goes under the mails of `a`: its own signature, else the one by default.
    pub(super) fn signature_of(&self, a: &Account) -> String {
        let own = self.synced().signature(&a.signature);
        if own.trim().is_empty() { self.synced().signature(&self.settings().signature) } else { own }
    }

    /// The signature of the file `was` changed, or a new one: its file. The first one is the one by default.
    pub fn save_signature(&self, was: Option<&str>, name: &str, text: &str) -> Result<String> {
        self.files.sound()?;
        let first = self.signatures().is_empty();
        let file = self.synced().save_signature(was, name, text)?;
        if let Some(was) = was.filter(|w| **w != file) { self.signature_is(was, &file)?; }
        if first { self.set_settings(Settings { signature: file.clone(), ..self.settings() })?; }
        Ok(file)
    }

    pub fn delete_signature(&self, file: &str) -> Result<()> {
        self.files.sound()?;
        self.synced().delete_signature(file)?;
        self.signature_is(file, "")
    }

    /// Those who had the signature `was` have `now`.
    fn signature_is(&self, was: &str, now: &str) -> Result<()> {
        if self.settings().signature == was { self.set_settings(Settings { signature: now.into(), ..self.settings() })?; }
        let mut all = self.accounts();
        if !all.iter().any(|a| a.signature == was) { return Ok(()); }
        for a in all.iter_mut().filter(|a| a.signature == was) { a.signature = now.into(); }
        self.set_accounts(all)
    }
}
