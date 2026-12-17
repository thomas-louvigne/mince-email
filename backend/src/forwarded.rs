//! The copies of the attachments sent on: a folder for each mail, in the cache, from when
//! it is started to when its draft is sent or deleted.

use crate::folder::Synced;
use chrono::{DateTime, Utc};
use mince_core::compose::Draft;
use mince_core::wire::Saved;
use std::path::{Path, PathBuf};

/// The name of the folder of a mail: when it was started.
const NAME: &str = "%Y%m%d%H%M%S%6f";

/// What is in the folder of a mail that has a draft.
const HAS_DRAFT: &str = ".draft";

pub struct Forwarded(pub PathBuf);

impl Forwarded {
    /// A folder for the attachments of a mail started now.
    pub fn place(&self) -> PathBuf { self.0.join(Utc::now().format(NAME).to_string()) }

    /// The folders `draft` takes attachments from.
    fn of<'a>(&'a self, draft: &'a Draft) -> impl Iterator<Item = &'a Path> {
        // `..` has no file name: nothing is removed out of here
        draft.attachments.iter().filter_map(|a| Path::new(a).parent()).filter(|d| d.parent() == Some(&self.0) && d.file_name().is_some())
    }

    /// `draft` is saved: its attachments stay until it is sent or deleted, wherever it is by then.
    pub fn keep(&self, draft: &Draft) { self.of(draft).for_each(mark); }

    /// `draft` is sent or deleted, `left` are the others.
    pub fn drop_those_of(&self, draft: &Draft, left: &[Saved]) {
        for dir in self.of(draft).filter(|d| !left.iter().any(|s| self.of(&s.draft).any(|o| o == *d))) { let _ = std::fs::remove_dir_all(dir); }
    }

    /// Those of the mails closed without a draft removed. Not those of the last week: a mail
    /// may be being written in another window.
    /// shortcut: those of a draft deleted out of the program stay, until the cache is emptied.
    pub fn clean(&self, synced: &Synced, now: DateTime<Utc>) {
        let Ok(all) = std::fs::read_dir(&self.0) else { return };
        // Drafts that can't be read now may name some
        let drafts = match std::fs::read_dir(synced.0.join("drafts")) {
            Ok(files) => files.map(|f| std::fs::read_to_string(f?.path())).collect::<std::io::Result<Vec<_>>>(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && synced.0.exists() => Ok(vec![]),
            Err(e) => Err(e),
        };
        let Ok(drafts) = drafts else { return };
        let week_ago = (now - chrono::TimeDelta::days(7)).format(NAME).to_string();
        for e in all.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // Saved before they were marked
            if drafts.iter().any(|d| d.contains(&name)) { mark(&e.path()); }
            if name < week_ago && !e.path().join(HAS_DRAFT).exists() { let _ = std::fs::remove_dir_all(e.path()); }
        }
    }
}

/// A folder, not a file: it never replaces an attachment.
fn mark(dir: &Path) { let _ = std::fs::create_dir(dir.join(HAS_DRAFT)); }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::save;

    #[test]
    fn copies_stay_as_long_as_their_draft() {
        let dir = tempfile::tempdir().unwrap();
        let (synced, sent_on) = (Synced(dir.path().join("Mails")), Forwarded(dir.path().join("forwarded")));
        let left = || { let mut n: Vec<_> = std::fs::read_dir(&sent_on.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); n.sort(); n };
        for name in ["20261201000000000000", "20261202000000000000", "20261203000000000000", "20261217000000000000"] { save(&sent_on.0.join(name), "a.txt", b"a").unwrap(); }
        let naming = |name: &str| Draft { attachments: vec![sent_on.0.join(name).join("a.txt").display().to_string()], ..Draft::default() };
        let now = DateTime::parse_from_rfc3339("2026-12-18T00:00:00Z").unwrap().to_utc();
        // The synced folder is not there, perhaps on a disk unplugged: nothing is known of the drafts
        sent_on.clean(&synced, now);
        assert_eq!(left().len(), 4);
        synced.save_draft(None, &naming("20261202000000000000")).unwrap();
        sent_on.keep(&naming("20261203000000000000"));
        sent_on.clean(&synced, now);
        assert_eq!(left(), ["20261202000000000000", "20261203000000000000", "20261217000000000000"]);
        // Another synced folder, the drafts left in the first one
        let other = Synced(dir.path().join("Other"));
        std::fs::create_dir(&other.0).unwrap();
        sent_on.clean(&other, now);
        assert_eq!(left().len(), 3);
        // Another draft has the same
        sent_on.drop_those_of(&naming("20261202000000000000"), &synced.drafts());
        assert_eq!(left().len(), 3);
        sent_on.drop_those_of(&naming("20261202000000000000"), &[]);
        assert_eq!(left(), ["20261203000000000000", "20261217000000000000"]);
        for elsewhere in ["..", ".", "../Mails", "20261203000000000000/.draft"] { sent_on.drop_those_of(&naming(elsewhere), &[]); }
        assert!(left().len() == 2 && synced.drafts().len() == 1);
    }
}
