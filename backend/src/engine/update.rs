//! The new versions of the program, looked for where they are published.

use super::*;
use mince_core::update::{Manifest, Update, MANIFEST};

impl Engine {
    /// A newer version than the one that runs. Not `asked` by the user: only when the
    /// settings say so and it was not skipped, and a failure is not told.
    pub fn new_version(&self, asked: bool) -> Result<Option<Update>> {
        if asked { return self.published(); }
        let s = self.settings();
        if !s.check_updates { return Ok(None); }
        Ok(self.published().ok().flatten().filter(|u| u.version != s.skipped_version))
    }

    fn published(&self) -> Result<Option<Update>> {
        let page = self.network.page(MANIFEST).ok_or_else(|| Error::Network(String::new()))?;
        let manifest: Manifest = serde_json::from_str(&page).map_err(|e| Error::Network(e.to_string()))?;
        Ok(manifest.newer(env!("CARGO_PKG_VERSION")))
    }
}
