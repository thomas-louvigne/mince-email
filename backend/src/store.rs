//! The cache of this computer (SQLite): the folders, the mails with their source,
//! and their texts for the search. The servers have it all: it may be deleted.

use crate::{parse, Result};
use mince_core::mail::{Envelope, Flags, Folder, FolderKind, MailId};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Changed with the tables: an older cache is made again.
const VERSION: i32 = 2;

const TABLES: &str = "
CREATE TABLE folders (account TEXT, name TEXT, label TEXT, kind TEXT, validity INTEGER DEFAULT 0, PRIMARY KEY (account, name));
CREATE TABLE mails (
    id INTEGER PRIMARY KEY, account TEXT, folder TEXT, uid INTEGER, message_id TEXT, date INTEGER,
    seen INTEGER, starred INTEGER, answered INTEGER, envelope TEXT, raw BLOB, UNIQUE (account, folder, uid));
CREATE INDEX mails_by_date ON mails (account, folder, date DESC);
CREATE INDEX mails_by_message ON mails (message_id);
CREATE VIRTUAL TABLE texts USING fts5 (people, subject, body, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2');
CREATE TABLE files (name TEXT PRIMARY KEY, hash INTEGER);
";

const ENVELOPE: &str = "account, folder, uid, envelope, seen, starred, answered";

pub struct Store(Mutex<Connection>);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
        match Self::prepare(Connection::open(path)?) {
            Ok(store) => Ok(store),
            // A cache damaged or of another version: the servers have the mails
            Err(_) => {
                for end in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{end}", path.display())); }
                Self::prepare(Connection::open(path)?)
            }
        }
    }

    #[cfg(test)]
    pub fn memory() -> Self { Self::prepare(Connection::open_in_memory().unwrap()).unwrap() }

    fn prepare(db: Connection) -> Result<Self> {
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA secure_delete = ON;")?;
        match db.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))? {
            0 => { db.execute_batch(TABLES)?; db.pragma_update(None, "user_version", VERSION)?; }
            VERSION => {}
            v => return Err(crate::Error::Storage(format!("version {v}"))),
        }
        Ok(Self(Mutex::new(db)))
    }

    /// A panic elsewhere while it was held leaves the database itself sound.
    fn db(&self) -> MutexGuard<'_, Connection> { self.0.lock().unwrap_or_else(PoisonError::into_inner) }

    // Folders

    pub fn folders(&self) -> Result<Vec<Folder>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT account, name, label, kind, (SELECT count(*) FROM mails m WHERE m.account = f.account AND m.folder = f.name AND NOT seen) FROM folders f")?;
        let mut all = q.query_map([], |r| Ok(Folder { account: r.get(0)?, name: r.get(1)?, label: r.get(2)?, kind: kind_read(&r.get::<_, String>(3)?), unread: r.get(4)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        all.sort_by(|a, b| (&a.account, a.kind, a.label.to_lowercase()).cmp(&(&b.account, b.kind, b.label.to_lowercase())));
        Ok(all)
    }

    /// The folders of `account` as the server has them; the mails of those gone go too.
    pub fn set_folders(&self, account: &str, folders: &[Folder]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let known: Vec<String> = tx.prepare("SELECT name FROM folders WHERE account = ?")?.query_map([account], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for name in known.iter().filter(|n| !folders.iter().any(|f| f.name == **n)) {
            forget(&tx, account, name)?;
            tx.execute("DELETE FROM folders WHERE account = ? AND name = ?", [account, name])?;
        }
        for f in folders {
            tx.execute("INSERT INTO folders (account, name, label, kind) VALUES (?, ?, ?, ?) ON CONFLICT DO UPDATE SET label = excluded.label, kind = excluded.kind",
                params![account, f.name, f.label, kind_written(f.kind)])?;
        }
        Ok(tx.commit()?)
    }

    /// The folder of `account` used for `kind`.
    pub fn folder_of(&self, account: &str, kind: FolderKind) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT name FROM folders WHERE account = ? AND kind = ? ORDER BY length(name) LIMIT 1", params![account, kind_written(kind)], |r| r.get(0)).optional()?)
    }

    /// The numbers of `folder` have the meaning `validity`: those known under another are forgotten.
    pub fn check_validity(&self, account: &str, folder: &str, validity: u32) -> Result<()> {
        let db = self.db();
        let known: Option<u32> = db.query_row("SELECT validity FROM folders WHERE account = ? AND name = ?", [account, folder], |r| r.get(0)).optional()?;
        if known != Some(validity) {
            forget(&db, account, folder)?;
            db.execute("UPDATE folders SET validity = ? WHERE account = ? AND name = ?", params![validity, account, folder])?;
        }
        Ok(())
    }

    // Mails

    /// The numbers and flags of the mails of `folder`.
    pub fn known(&self, account: &str, folder: &str) -> Result<Vec<(u32, Flags)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT uid, seen, starred, answered FROM mails WHERE account = ? AND folder = ?")?;
        Ok(q.query_map([account, folder], |r| Ok((r.get(0)?, flags(r, 1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Messages added, read here; their envelopes.
    pub fn add(&self, mails: Vec<(MailId, Flags, Vec<u8>)>) -> Result<Vec<Envelope>> {
        // Read before the database is held
        let read: Vec<(Envelope, String, Vec<u8>)> = mails.into_iter().map(|(id, flags, raw)| (parse::envelope(id, flags, &raw), parse::text(&raw), raw)).collect();
        let mut db = self.db();
        let tx = db.transaction()?;
        for (e, text, raw) in &read {
            let json = serde_json::to_string(e).map_err(|e| crate::Error::Storage(e.to_string()))?;
            let new = tx.execute("INSERT OR IGNORE INTO mails (account, folder, uid, message_id, date, seen, starred, answered, envelope, raw) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![e.id.account, e.id.folder, e.id.uid, e.message_id, e.date, e.flags.seen, e.flags.starred, e.flags.answered, json, raw])?;
            if new == 0 { continue; }
            let people: Vec<String> = [&e.from].into_iter().chain(&e.to).chain(&e.cc).map(ToString::to_string).collect();
            tx.execute("INSERT INTO texts (rowid, people, subject, body) VALUES (?, ?, ?, ?)", params![tx.last_insert_rowid(), people.join(" "), e.subject, text])?;
        }
        tx.commit()?;
        Ok(read.into_iter().map(|(e, ..)| e).collect())
    }

    pub fn set_flags(&self, id: &MailId, f: Flags) -> Result<()> {
        self.db().execute("UPDATE mails SET seen = ?, starred = ?, answered = ? WHERE account = ? AND folder = ? AND uid = ?", params![f.seen, f.starred, f.answered, id.account, id.folder, id.uid])?;
        Ok(())
    }

    pub fn remove(&self, id: &MailId) -> Result<()> {
        let db = self.db();
        let row: Option<i64> = db.query_row("SELECT id FROM mails WHERE account = ? AND folder = ? AND uid = ?", params![id.account, id.folder, id.uid], |r| r.get(0)).optional()?;
        if let Some(row) = row {
            db.execute("DELETE FROM texts WHERE rowid = ?", [row])?;
            db.execute("DELETE FROM mails WHERE id = ?", [row])?;
        }
        Ok(())
    }

    /// Everything of `account`.
    pub fn remove_account(&self, account: &str) -> Result<()> { self.set_folders(account, &[]) }

    pub fn mail(&self, id: &MailId) -> Result<Option<(Envelope, Vec<u8>)>> {
        let db = self.db();
        let mut q = db.prepare_cached(&format!("SELECT {ENVELOPE}, raw FROM mails WHERE account = ? AND folder = ? AND uid = ?"))?;
        Ok(q.query_row(params![id.account, id.folder, id.uid], |r| Ok((envelope(r)?, r.get(7)?))).optional()?)
    }

    /// The mails of `folder`, the latest first.
    pub fn list(&self, account: &str, folder: &str, limit: usize) -> Result<Vec<Envelope>> {
        self.envelopes("WHERE account = ?1 AND folder = ?2 ORDER BY date DESC LIMIT ?3", params![account, folder, limit as i64])
    }

    /// The mails of every inbox together, the latest first.
    pub fn inboxes(&self, limit: usize) -> Result<Vec<Envelope>> {
        self.envelopes("WHERE (account, folder) IN (SELECT account, name FROM folders WHERE kind = 'inbox') ORDER BY date DESC LIMIT ?1", params![limit as i64])
    }

    /// The mails starred of every account, each once, the latest first.
    pub fn starred(&self, limit: usize) -> Result<Vec<Envelope>> {
        self.envelopes("WHERE starred AND (account, folder) NOT IN (SELECT account, name FROM folders WHERE kind IN ('junk', 'trash'))
            GROUP BY account, CASE message_id WHEN '' THEN id ELSE message_id END ORDER BY date DESC LIMIT ?1", params![limit as i64])
    }

    /// The mails of the folders of `kinds` since `date`, of every account.
    pub fn since(&self, date: i64, except: &[FolderKind]) -> Result<Vec<Envelope>> {
        let skipped: Vec<(String, String)> = self.folders()?.into_iter().filter(|f| except.contains(&f.kind)).map(|f| (f.account, f.name)).collect();
        let mut all = self.envelopes("WHERE date >= ?1 ORDER BY date DESC", params![date])?;
        all.retain(|e| !skipped.iter().any(|(a, f)| *a == e.id.account && *f == e.id.folder));
        Ok(all)
    }

    /// The other mails of the conversation of `e`, in any folder of its account.
    pub fn conversation(&self, e: &Envelope) -> Result<Vec<Envelope>> {
        let ids: Vec<&String> = e.references.iter().chain([&e.message_id]).filter(|i| !i.is_empty()).collect();
        let ids = serde_json::to_string(&ids).unwrap_or_default();
        self.envelopes("WHERE account = ?1 AND (message_id IN (SELECT value FROM json_each(?2)) OR EXISTS (SELECT 1 FROM json_each(mails.envelope, '$.references') r JOIN json_each(?2) i ON r.value = i.value))
            GROUP BY CASE message_id WHEN '' THEN id ELSE message_id END ORDER BY date", params![e.id.account, ids])
    }

    /// The mails holding every word of `query` (the beginning of a word is enough),
    /// in their people, subject or text; the latest first.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Envelope>> {
        // In quotes, the syntax of FTS5 has no effect
        let words: Vec<String> = query.split_whitespace().map(|w| format!("\"{}\"*", w.replace('"', ""))).filter(|w| w.chars().any(char::is_alphanumeric)).collect();
        if words.is_empty() { return Ok(vec![]); }
        self.envelopes("WHERE id IN (SELECT rowid FROM texts WHERE texts MATCH ?1) ORDER BY date DESC LIMIT ?2", params![words.join(" "), limit as i64])
    }

    fn envelopes(&self, rest: &str, values: &[&dyn rusqlite::ToSql]) -> Result<Vec<Envelope>> {
        let db = self.db();
        let mut q = db.prepare_cached(&format!("SELECT {ENVELOPE} FROM mails {rest}"))?;
        Ok(q.query_map(values, envelope)?.collect::<rusqlite::Result<_>>()?)
    }

    // The files this computer wrote in the synced folder

    /// The hash of the file `name` as this computer wrote it.
    pub fn file(&self, name: &str) -> Result<Option<i64>> {
        Ok(self.db().query_row("SELECT hash FROM files WHERE name = ?", [name], |r| r.get(0)).optional()?)
    }

    pub fn files(&self) -> Result<Vec<(String, i64)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT name, hash FROM files")?;
        Ok(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_file(&self, name: &str, hash: i64) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO files VALUES (?, ?)", params![name, hash])?;
        Ok(())
    }

    pub fn forget_file(&self, name: &str) -> Result<()> { self.db().execute("DELETE FROM files WHERE name = ?", [name])?; Ok(()) }
}

/// The mails of a folder out of the cache.
fn forget(db: &Connection, account: &str, folder: &str) -> Result<()> {
    db.execute("DELETE FROM texts WHERE rowid IN (SELECT id FROM mails WHERE account = ? AND folder = ?)", [account, folder])?;
    db.execute("DELETE FROM mails WHERE account = ? AND folder = ?", [account, folder])?;
    Ok(())
}

fn flags(r: &Row, at: usize) -> rusqlite::Result<Flags> { Ok(Flags { seen: r.get(at)?, starred: r.get(at + 1)?, answered: r.get(at + 2)? }) }

fn envelope(r: &Row) -> rusqlite::Result<Envelope> {
    let e: Envelope = serde_json::from_str(&r.get::<_, String>(3)?).map_err(|e| rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e)))?;
    Ok(Envelope { id: MailId { account: r.get(0)?, folder: r.get(1)?, uid: r.get(2)? }, flags: flags(r, 4)?, ..e })
}

fn kind_written(kind: FolderKind) -> String { serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default() }

fn kind_read(s: &str) -> FolderKind { serde_json::from_value(s.into()).unwrap_or_default() }

#[cfg(test)]
mod tests;
