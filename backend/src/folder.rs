//! The synced folder: org-mode and Markdown files the user takes from one
//! computer to the other, with git, Syncthing or anything else.
//!
//! - `drafts/`: the mails being written
//! - `sent/`: the mails sent, as they were written
//! - `recent/`: the mails of the last days, written and removed by the program
//! - `kept/`: the mails the user chose to keep, with their attachments
//! - `signatures/`
//! - `rules.yaml`: the rules that sort the mails received
//! - `phrases/`: what an empty inbox and an empty folder of spam say

use crate::store::Store;
use crate::{config, html, parse, Error, Result};
use chrono::{DateTime, Utc};
use mince_core::compose::Draft;
use mince_core::mail::{Envelope, FolderKind, Mail};
use mince_core::names::fold;
use mince_core::signature::Signature;
use mince_core::wire::Saved;
use mince_core::{mailfile, Format};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Synced(pub PathBuf);

/// Times are in UTC: each computer writes the same file for the same mail.
fn when(date: i64) -> DateTime<Utc> { DateTime::from_timestamp(date, 0).unwrap_or_default() }

fn hash(text: &str) -> i64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)) as i64
}

impl Synced {
    // Drafts and mails sent

    /// The draft saved, in its file when it has one; the name of its file.
    pub fn save_draft(&self, file: Option<&str>, draft: &Draft) -> Result<String> {
        let ext = draft.format.ext();
        let name = match file {
            // Its format may have changed since
            Some(f) => format!("{}.{ext}", stem(f)),
            None => format!("{}.{ext}", Utc::now().format("%Y%m%d-%H%M%S-%6f")),
        };
        config::write(&self.draft(&name)?, &draft.to_file())?;
        if let Some(old) = file.filter(|f| **f != name) { self.delete_draft(old)?; }
        Ok(name)
    }

    /// The drafts, the last one written first.
    pub fn drafts(&self) -> Vec<Saved> {
        let mut found: Vec<(std::time::SystemTime, Saved)> = std::fs::read_dir(self.0.join("drafts")).into_iter().flatten().flatten().filter_map(|e| {
            let file = e.file_name().to_str()?.to_string();
            let format = Format::of_path(&file)?;
            Some((e.metadata().ok()?.modified().ok()?, Saved { draft: Draft::from_file(&std::fs::read_to_string(e.path()).ok()?, format), file }))
        }).collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.file.cmp(&a.1.file)));
        found.into_iter().map(|(_, s)| s).collect()
    }

    pub fn delete_draft(&self, file: &str) -> Result<()> { gone_is_fine(std::fs::remove_file(self.draft(file)?)) }

    fn draft(&self, file: &str) -> Result<PathBuf> {
        if file.contains(['/', '\\']) || file.starts_with('.') || file.is_empty() { return Err(Error::NotFound); }
        Ok(self.0.join("drafts").join(file))
    }

    /// The mail sent kept as it was written.
    pub fn keep_sent(&self, draft: &Draft, message_id: &str) -> Result<()> {
        let day = Utc::now().format("%Y-%m-%d").to_string();
        config::write(&self.0.join("sent").join(mailfile::file_name(&day, &draft.subject, message_id, draft.format)), &draft.to_file())
    }

    /// The signature `name`, empty when there is none.
    pub fn signature(&self, name: &str) -> String {
        self.signature_path(name).ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()
    }

    /// The signatures, in the order of their names.
    pub fn signatures(&self) -> Vec<Signature> {
        let mut all: Vec<Signature> = std::fs::read_dir(self.0.join("signatures")).into_iter().flatten().flatten().filter_map(|e| {
            let file = e.file_name().to_str().filter(|f| !f.starts_with('.'))?.to_string();
            Some(Signature { text: std::fs::read_to_string(e.path()).ok()?, file })
        }).collect();
        all.sort_by_cached_key(|s| (fold(s.label()), s.file.clone()));
        all
    }

    /// The signature `name` written, in the place of the file `was` when there is one; its file.
    pub fn save_signature(&self, was: Option<&str>, name: &str, text: &str) -> Result<String> {
        let (name, dir) = (name.trim(), self.0.join("signatures"));
        if name.is_empty() || name.starts_with('.') || name.contains(|c: char| matches!(c, '/' | '\\') || c.is_control()) { return Err(Error::Config("error_signature_name")); }
        if text.trim().is_empty() { return Err(Error::Config("error_signature_empty")); }
        let file = format!("{name}.{}", was.and_then(|w| w.rsplit_once('.')).map_or("txt", |(_, ext)| ext));
        if was != Some(file.as_str()) {
            if self.signatures().iter().any(|s| fold(s.label()) == fold(name) && Some(s.file.as_str()) != was) { return Err(Error::Config("error_signature_exists")); }
            if let Some(was) = was { std::fs::rename(self.signature_path(was)?, dir.join(&file))?; }
        }
        config::write(&dir.join(&file), &format!("{}\n", text.trim_end()))?;
        Ok(file)
    }

    pub fn delete_signature(&self, file: &str) -> Result<()> { gone_is_fine(std::fs::remove_file(self.signature_path(file)?)) }

    fn signature_path(&self, file: &str) -> Result<PathBuf> {
        if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') { return Err(Error::NotFound); }
        Ok(self.0.join("signatures").join(file))
    }

    // Mails received

    /// The mail and its attachments kept in `kept/`; the path of its file.
    pub fn keep(&self, mail: &Mail, raw: &[u8], format: Format) -> Result<PathBuf> {
        let path = self.0.join("kept").join(name_of(&mail.envelope, format));
        if !path.exists() { config::write(&path, &written(mail, raw, format))?; }
        if !mail.attachments.is_empty() { save_attachments(raw, &path.with_extension(""))?; }
        Ok(path)
    }

    /// `recent/` holds the mails since `days` days: those missing are written,
    /// those older removed. A file the user changed is never removed, and one
    /// they deleted does not come back.
    pub fn update_recent(&self, store: &Store, days: u32, format: Format, now: i64) -> Result<()> {
        let dir = self.0.join("recent");
        let since = now - i64::from(days) * 86_400;
        let wanted = if days == 0 { vec![] } else { store.since(since, &[FolderKind::Drafts, FolderKind::Junk, FolderKind::Trash])? };
        let mut names = std::collections::HashSet::new();
        for e in &wanted {
            let name = name_of(e, format);
            if !names.insert(name.clone()) || (store.file(&name)?.is_some() && !store.is_old(&name)?) { continue; }
            let Some((envelope, raw)) = store.mail(&e.id)? else { continue };
            let text = written(&parse::mail(envelope, &raw, false), &raw, format);
            let path = dir.join(&name);
            // Another computer wrote it, or the user did: left as it is
            let ours = |was| std::fs::read_to_string(&path).is_ok_and(|t| hash(&t) == was);
            // One of an older version is written again, unless the user changed or deleted it
            if store.file(&name)?.map_or_else(|| !path.exists(), ours) { config::write(&path, &text)?; }
            store.set_file(&name, hash(&text))?;
        }
        for (name, was) in store.files()?.into_iter().filter(|(n, _)| !names.contains(n)) {
            let path = dir.join(&name);
            if std::fs::read_to_string(&path).is_ok_and(|t| hash(&t) == was) { gone_is_fine(std::fs::remove_file(&path))?; }
            store.forget_file(&name)?;
        }
        Ok(())
    }
}

fn stem(file: &str) -> &str { file.rsplit_once('.').map_or(file, |(s, _)| s) }

fn gone_is_fine(r: std::io::Result<()>) -> Result<()> {
    match r { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()), _ => Ok(()) }
}

fn name_of(e: &Envelope, format: Format) -> String {
    // A mail without a Message-ID is known by its place
    let id = if e.message_id.is_empty() { format!("{}/{}/{}", e.id.account, e.id.folder, e.id.uid) } else { e.message_id.clone() };
    mailfile::file_name(&when(e.date).format("%Y-%m-%d").to_string(), &e.subject, &id, format)
}

fn written(mail: &Mail, raw: &[u8], format: Format) -> String {
    let body = parse::source_html(raw).map(|h| html::to_markup(&h, format));
    mailfile::received(mail, body.as_deref(), &when(mail.envelope.date).format("%Y-%m-%d %H:%M UTC").to_string(), format)
}

/// The attachments of the message `raw` written in `dir`; nothing there is replaced.
pub fn save_attachments(raw: &[u8], dir: &Path) -> Result<Vec<PathBuf>> {
    let mut saved = vec![];
    for (name, content) in (0..).map_while(|i| parse::attachment(raw, i)) { saved.push(save(dir, &name, &content)?); }
    Ok(saved)
}

/// `content` written in `dir` as `name`, or `name (2)`… when another file has it.
pub fn save(dir: &Path, name: &str, content: &[u8]) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let (base, ext) = name.rsplit_once('.').map_or((name, String::new()), |(b, e)| (b, format!(".{e}")));
    for n in 1.. {
        let path = dir.join(if n == 1 { name.to_string() } else { format!("{base} ({n}){ext}") });
        if std::fs::read(&path).is_ok_and(|c| c == content) { return Ok(path); }
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => { std::io::Write::write_all(&mut f, content)?; return Ok(path); }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::testing::{id, message, MIXED};
    use mince_core::mail::{Flags, Folder};

    const NOW: i64 = 1_797_502_800;

    fn setup() -> (tempfile::TempDir, Synced, Store) {
        let d = tempfile::tempdir().unwrap();
        let store = Store::memory();
        store.set_folders("work", &[Folder { account: "work".into(), name: "INBOX".into(), label: "INBOX".into(), kind: FolderKind::Inbox, unread: 0, sign: None }]).unwrap();
        store.add(vec![(id(1), Flags::default(), message("<a@x>", "Lunch", "* noon"))]).unwrap();
        let synced = Synced(d.path().join("Mails"));
        (d, synced, store)
    }

    fn recent(s: &Synced) -> Vec<PathBuf> { std::fs::read_dir(s.0.join("recent")).into_iter().flatten().flatten().map(|e| e.path()).collect() }

    #[test]
    fn drafts_saved_changed_and_deleted() {
        let (_d, s, _) = setup();
        let mut draft = Draft { subject: "One".into(), ..Draft::default() };
        let file = s.save_draft(None, &draft).unwrap();
        draft.format = Format::Markdown;
        let moved = s.save_draft(Some(&file), &draft).unwrap();
        assert!(file.ends_with(".org") && moved.ends_with(".md"));
        assert_eq!(s.drafts(), [Saved { file: moved.clone(), draft }]);
        s.delete_draft(&moved).unwrap();
        s.delete_draft(&moved).unwrap();
        assert!(s.drafts().is_empty());
        for bad in ["../x.org", "", ".x"] { assert_eq!(s.delete_draft(bad), Err(Error::NotFound)); }
    }

    #[test]
    fn recent_mails_come_and_go() {
        let (_d, s, store) = setup();
        s.update_recent(&store, 30, Format::Org, NOW).unwrap();
        let files = recent(&s);
        assert_eq!(files.len(), 1);
        assert!(std::fs::read_to_string(&files[0]).unwrap().contains("#+TITLE: Lunch\n") );
        s.update_recent(&store, 30, Format::Org, NOW + 31 * 86_400).unwrap();
        assert!(recent(&s).is_empty() && store.files().unwrap().is_empty());
        // Still in the cache
        assert!(store.mail(&id(1)).unwrap().is_some());
    }

    #[test]
    fn files_of_an_older_version_are_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mail.db");
        for (changed, after) in [(false, "#+TITLE"), (true, "mine")] {
            let (_d, s, _) = setup();
            let store = Store::open(&path).unwrap();
            store.add(vec![(id(1), Flags::default(), message("<a@x>", "Lunch", "noon"))]).unwrap();
            s.update_recent(&store, 30, Format::Org, NOW).unwrap();
            let file = recent(&s).remove(0);
            let name = file.file_name().unwrap().to_str().unwrap();
            std::fs::write(&file, if changed { "mine" } else { "[[shell:id]]" }).unwrap();
            store.set_file(name, hash("[[shell:id]]")).unwrap();
            drop(store);
            rusqlite::Connection::open(&path).unwrap().execute_batch("ALTER TABLE files DROP COLUMN old; ALTER TABLE folders DROP COLUMN last; ALTER TABLE mails DROP COLUMN arrived; PRAGMA user_version = 3").unwrap();
            let store = Store::open(&path).unwrap();
            s.update_recent(&store, 30, Format::Org, NOW).unwrap();
            assert!(std::fs::read_to_string(&file).unwrap().starts_with(after) && !store.is_old(name).unwrap());
            store.forget_file(name).unwrap();
        }
    }

    #[test]
    fn what_the_user_did_is_respected() {
        let (_d, s, store) = setup();
        s.update_recent(&store, 30, Format::Org, NOW).unwrap();
        let path = recent(&s).remove(0);
        std::fs::write(&path, "my notes").unwrap();
        s.update_recent(&store, 30, Format::Org, NOW).unwrap();
        s.update_recent(&store, 0, Format::Org, NOW).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "my notes");
        // Deleted by the user: not written again
        std::fs::remove_file(&path).unwrap();
        s.update_recent(&store, 30, Format::Org, NOW).unwrap();
        std::fs::remove_file(recent(&s).remove(0)).unwrap();
        s.update_recent(&store, 30, Format::Org, NOW).unwrap();
        assert!(recent(&s).is_empty());
    }

    #[test]
    fn two_computers_write_the_same_files() {
        let (_d, s, store) = setup();
        let (_e, other, store2) = setup();
        s.update_recent(&store, 30, Format::Markdown, NOW).unwrap();
        other.update_recent(&store2, 30, Format::Markdown, NOW).unwrap();
        let (a, b) = (recent(&s).remove(0), recent(&other).remove(0));
        assert_eq!((a.file_name(), std::fs::read(&a).unwrap()), (b.file_name(), std::fs::read(&b).unwrap()));
    }

    #[test]
    fn mails_kept_with_their_attachments() {
        let (_d, s, _) = setup();
        let mail = parse::mail(parse::envelope(id(2), Flags::default(), MIXED), MIXED, false);
        let path = s.keep(&mail, MIXED, Format::Markdown).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("attachment: \"notes.txt\""));
        assert_eq!(std::fs::read(path.with_extension("").join("notes.txt")).unwrap(), b"note");
        assert_eq!(s.keep(&mail, MIXED, Format::Markdown).unwrap(), path);
    }

    #[test]
    fn attachments_replace_nothing() {
        let d = tempfile::tempdir().unwrap();
        let at = |c: &[u8]| save(d.path(), "a.txt", c).unwrap().file_name().unwrap().to_str().unwrap().to_string();
        assert_eq!([at(b"1"), at(b"2"), at(b"1"), at(b"2")], ["a.txt", "a (2).txt", "a.txt", "a (2).txt"]);
    }

    #[test]
    fn sent_and_signatures() {
        let (_d, s, _) = setup();
        s.keep_sent(&Draft { subject: "Hi".into(), ..Draft::default() }, "z@x").unwrap();
        assert_eq!(std::fs::read_dir(s.0.join("sent")).unwrap().count(), 1);
        config::write(&s.0.join("signatures/me.org"), "Me").unwrap();
        assert_eq!([s.signature("me.org"), s.signature("gone"), s.signature("../drafts/x"), s.signature("")], ["Me", "", "", ""]);
    }
}
