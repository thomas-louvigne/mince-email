//! The cache of this computer (SQLite): the folders, the mails with their source,
//! and their texts for the search. The servers have it all: it may be deleted.

use crate::server::Flag;
use crate::{parse, Result};
use mince_core::mail::{tag, Envelope, Flags, Folder, FolderKind, MailId};
use mince_core::query::Query;
use mince_core::threads::Links;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};

mod arrivals;
mod contacts;

/// Changed with the tables: an older cache is made again.
const VERSION: i32 = 5;

const TABLES: &str = "
CREATE TABLE folders (account TEXT, name TEXT, label TEXT, kind TEXT, validity INTEGER DEFAULT 0, sign TEXT, last INTEGER, PRIMARY KEY (account, name));
CREATE TABLE mails (
    id INTEGER PRIMARY KEY, account TEXT, folder TEXT, uid INTEGER, message_id TEXT, date INTEGER,
    seen INTEGER, starred INTEGER, answered INTEGER, envelope TEXT, raw BLOB, arrived INTEGER DEFAULT 0, UNIQUE (account, folder, uid));
CREATE INDEX mails_by_date ON mails (account, folder, date DESC);
CREATE INDEX mails_by_message ON mails (message_id);
CREATE VIRTUAL TABLE texts USING fts5 (people, subject, body, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2');
CREATE TABLE files (name TEXT PRIMARY KEY, hash INTEGER, old INTEGER DEFAULT 0);
";


const ENVELOPE: &str = "account, folder, uid, envelope, seen, starred, answered, (SELECT json_group_array(DISTINCT f.label) FROM mails o
    JOIN folders f ON f.account = o.account AND f.name = o.folder AND f.kind = 'other' WHERE o.message_id = mails.message_id AND o.message_id != '' AND o.account = mails.account)";

/// The same mail in another folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Copy { pub id: MailId, pub kind: FolderKind, pub label: String }

/// What tells a mail once it is in another folder: its `Message-ID`, its date, its size.
#[derive(Debug, Clone)]
pub struct Print(String, i64, i64);

pub struct Store {
    db: Mutex<Connection>,
    /// The numbers of a folder changed, see `renumbered`.
    renumbered: AtomicBool,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            // The mails are for their owner alone
            #[cfg(unix)]
            std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        }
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
            // Only this was added since: the mails are not downloaded again
            v @ 2..=4 => {
                if v == 2 { db.execute_batch("ALTER TABLE folders ADD COLUMN sign TEXT")?; }
                // The files written until then may hold orders for Emacs: they are written again
                if v < 4 { db.execute_batch("ALTER TABLE files ADD COLUMN old INTEGER DEFAULT 1")?; }
                db.execute_batch(arrivals::UPGRADE)?;
                db.pragma_update(None, "user_version", VERSION)?;
            }
            VERSION => {}
            v => return Err(crate::Error::Storage(format!("version {v}"))),
        }
        db.execute_batch(arrivals::TABLES)?;
        db.execute_batch(contacts::TABLES)?;
        Ok(Self { db: Mutex::new(db), renumbered: AtomicBool::new(false) })
    }

    /// A panic elsewhere while it was held leaves the database itself sound.
    fn db(&self) -> MutexGuard<'_, Connection> { self.db.lock().unwrap_or_else(PoisonError::into_inner) }

    // Folders

    pub fn folders(&self) -> Result<Vec<Folder>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT account, name, label, kind, (SELECT count(*) FROM mails m WHERE m.account = f.account AND m.folder = f.name AND NOT seen), sign FROM folders f")?;
        let mut all = q.query_map([], |r| Ok(Folder { account: r.get(0)?, name: r.get(1)?, label: r.get(2)?, kind: kind_read(&r.get::<_, String>(3)?), unread: r.get(4)?, sign: r.get::<_, Option<String>>(5)?.and_then(|s| s.chars().next()) }))?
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
            tx.execute("INSERT INTO folders (account, name, label, kind, sign) VALUES (?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET label = excluded.label, kind = excluded.kind, sign = excluded.sign",
                params![account, f.name, f.label, kind_written(f.kind), f.sign.map(String::from)])?;
        }
        Ok(tx.commit()?)
    }

    /// A folder under another name, with those it holds and their mails.
    pub fn rename_folder(&self, f: &Folder, to: &str) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for (table, column) in [("folders", "name"), ("mails", "folder")] {
            tx.execute(&format!("UPDATE {table} SET {column} = ?3 || substr({column}, length(?2) + 1) WHERE account = ?1
                AND ({column} = ?2 OR substr({column}, 1, length(?2) + 1) IN (?2 || ?4, ?2 || ?5))"), params![f.account, f.name, to, f.sign.unwrap_or('/').to_string(), f.sign.unwrap_or('.').to_string()])?;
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
            if known.is_some_and(|k| k != 0) { self.renumbered.store(true, Relaxed); }
            forget(&db, account, folder)?;
            db.execute("UPDATE folders SET validity = ?, last = NULL WHERE account = ? AND name = ?", params![validity, account, folder])?;
        }
        Ok(())
    }

    /// Whether the numbers known of `folder` have the meaning `validity`.
    pub fn is_valid(&self, account: &str, folder: &str, validity: u32) -> Result<bool> {
        Ok(self.db().query_row("SELECT validity = ?3 FROM folders WHERE account = ?1 AND name = ?2", params![account, folder, validity], |r| r.get(0)).optional()?.unwrap_or(false))
    }

    /// Whether the numbers of a folder changed since the last time it was asked: those kept elsewhere may be of other mails now.
    pub fn renumbered(&self) -> bool { self.renumbered.swap(false, Relaxed) }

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
            let new = tx.execute("INSERT OR IGNORE INTO mails (account, folder, uid, message_id, date, seen, starred, answered, envelope, raw, arrived) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![e.id.account, e.id.folder, e.id.uid, e.message_id, e.date, e.flags.seen, e.flags.starred, e.flags.answered, json, raw, arrivals::arrives(&tx, e, raw.len())?])?;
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

    /// One flag of a mail changed.
    pub fn mark(&self, id: &MailId, flag: Flag, on: bool) -> Result<()> {
        let column = match flag { Flag::Seen => "seen", Flag::Starred => "starred", Flag::Answered => "answered" };
        self.db().execute(&format!("UPDATE mails SET {column} = ? WHERE account = ? AND folder = ? AND uid = ?"), params![on, id.account, id.folder, id.uid])?;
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
    pub fn remove_account(&self, account: &str) -> Result<()> { self.forget_settled(account)?; self.set_folders(account, &[]) }

    pub fn mail(&self, id: &MailId) -> Result<Option<(Envelope, Vec<u8>)>> {
        let db = self.db();
        let mut q = db.prepare_cached(&format!("SELECT {ENVELOPE}, raw FROM mails WHERE account = ? AND folder = ? AND uid = ?"))?;
        Ok(q.query_row(params![id.account, id.folder, id.uid], |r| Ok((envelope(r)?, r.get(8)?))).optional()?)
    }

    pub fn envelope(&self, id: &MailId) -> Result<Option<Envelope>> {
        Ok(self.envelopes("WHERE account = ?1 AND folder = ?2 AND uid = ?3", params![id.account, id.folder, id.uid])?.pop())
    }

    /// The other folders of its account with the very same mail, the inbox first.
    pub fn copies(&self, id: &MailId) -> Result<Vec<Copy>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT o.folder, o.uid, f.kind, f.label FROM mails m JOIN mails o ON o.message_id = m.message_id AND o.account = m.account AND o.id != m.id AND o.raw = m.raw
            JOIN folders f ON f.account = o.account AND f.name = o.folder WHERE m.account = ? AND m.folder = ? AND m.uid = ?")?;
        let mut all = q.query_map(params![id.account, id.folder, id.uid], |r| Ok(Copy {
            id: MailId { account: id.account.clone(), folder: r.get(0)?, uid: r.get(1)? }, kind: kind_read(&r.get::<_, String>(2)?), label: r.get(3)?,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        all.sort_by_key(|c| c.kind);
        Ok(all)
    }

    pub fn print(&self, id: &MailId) -> Result<Option<Print>> {
        Ok(self.db().query_row("SELECT message_id, date, length(raw) FROM mails WHERE account = ? AND folder = ? AND uid = ?", params![id.account, id.folder, id.uid], |r| Ok(Print(r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
    }

    /// The mail of this print in `folder`, the last one put there.
    pub fn find(&self, account: &str, folder: &str, p: &Print) -> Result<Option<MailId>> {
        let uid: Option<u32> = self.db().query_row("SELECT max(uid) FROM mails WHERE account = ? AND folder = ? AND message_id = ? AND date = ? AND length(raw) = ?", params![account, folder, p.0, p.1, p.2], |r| r.get(0))?;
        Ok(uid.map(|uid| MailId { account: account.into(), folder: folder.into(), uid }))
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

    /// What every mail that answers others answers.
    pub fn links(&self) -> Result<Links> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT message_id, json_extract(envelope, '$.references') FROM mails WHERE json_array_length(envelope, '$.references') > 0")?;
        let all = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Links(all.into_iter().map(|(id, answered)| {
            let answered: Vec<String> = serde_json::from_str(&answered).unwrap_or_default();
            std::iter::once(id).chain(answered).filter(|id| !id.is_empty()).collect()
        }).collect()))
    }

    /// The other mails of the conversation of `e`, in any folder of its account.
    pub fn conversation(&self, e: &Envelope) -> Result<Vec<Envelope>> {
        let links = self.links()?;
        let ids = serde_json::to_string(&links.whole(e)).unwrap_or_default();
        self.envelopes("WHERE account = ?1 AND (message_id IN (SELECT value FROM json_each(?2)) OR EXISTS (SELECT 1 FROM json_each(mails.envelope, '$.references') r JOIN json_each(?2) i ON r.value = i.value))
            GROUP BY CASE message_id WHEN '' THEN id ELSE message_id END ORDER BY date", params![e.id.account, ids])
    }

    /// The mails `query` asks for, the latest first: its words (the beginning of one is
    /// enough) in their people, subject or text. One in several folders is given once.
    pub fn search(&self, query: &Query, limit: usize) -> Result<Vec<Envelope>> { self.found(query, None, limit) }

    /// The numbers of the mails of `folder` that `query` finds; `arrived`: of those the rules have not seen.
    pub fn matching(&self, query: &Query, account: &str, folder: &str, arrived: bool) -> Result<HashSet<u32>> {
        Ok(self.found(query, Some((account, folder, arrived)), usize::MAX)?.into_iter().map(|e| e.id.uid).collect())
    }

    /// The mails `query` asks for, in this folder or everywhere.
    fn found(&self, query: &Query, place: Option<(&str, &str, bool)>, limit: usize) -> Result<Vec<Envelope>> {
        // In quotes, the syntax of FTS5 has no effect
        let quoted = |start: &str, all: &[String]| all.iter().filter(|w| w.contains(char::is_alphanumeric)).map(|w| format!("{start}\"{}\"*", w.replace('"', ""))).collect::<Vec<_>>();
        let people: Vec<String> = query.from.iter().chain(&query.to).cloned().collect();
        let terms = [quoted("", &query.words), quoted("subject : ", &query.subject), quoted("people : ", &people)].concat();
        let none = query.not.iter().flat_map(|q| [quoted("", &q.words), quoted("subject : ", &q.subject)].concat()).collect::<Vec<_>>().join(" OR ");
        // Only signs, which no text is indexed by
        if query.is_empty() || (terms.is_empty() && !query.words.is_empty()) { return Ok(vec![]); }
        let labels: HashMap<(String, String), String> = self.folders()?.into_iter().map(|f| ((f.account, f.name), f.label)).collect();
        let (terms, db) = (terms.join(" AND "), self.db());
        let mut values: Vec<&dyn rusqlite::ToSql> = vec![&terms, &none];
        if let Some((account, folder, arrived)) = &place { values.extend([account as &dyn rusqlite::ToSql, folder, arrived]); }
        let here = if place.is_some() { "account = ?3 AND folder = ?4 AND arrived >= ?5" } else { "TRUE" };
        let mut q = db.prepare_cached(&format!("SELECT {ENVELOPE} FROM mails WHERE (?1 = '' OR id IN (SELECT rowid FROM texts WHERE texts MATCH ?1))
            AND (?2 = '' OR id NOT IN (SELECT rowid FROM texts WHERE texts MATCH ?2)) AND {here} ORDER BY date DESC,
            (SELECT CASE kind WHEN 'inbox' THEN 0 WHEN 'other' THEN 1 WHEN 'archive' THEN 3 WHEN 'junk' THEN 4 WHEN 'trash' THEN 5 ELSE 2 END FROM folders f WHERE f.account = mails.account AND f.name = mails.folder)"))?;
        let mut found = vec![];
        let mut seen = HashSet::new();
        for e in q.query_map(values.as_slice(), envelope)? {
            let e = e?;
            let label = labels.get(&(e.id.account.clone(), e.id.folder.clone())).map_or("", String::as_str);
            if !query.fits(&e, label) || (place.is_none() && !e.message_id.is_empty() && !seen.insert((e.id.account.clone(), e.message_id.clone()))) { continue; }
            found.push(e);
            if found.len() == limit { break; }
        }
        Ok(found)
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

    /// Whether the file `name` was written by a version that did not tame its text.
    pub fn is_old(&self, name: &str) -> Result<bool> {
        Ok(self.db().query_row("SELECT old FROM files WHERE name = ?", [name], |r| r.get(0)).optional()?.unwrap_or(false))
    }

    pub fn files(&self) -> Result<Vec<(String, i64)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT name, hash FROM files")?;
        Ok(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_file(&self, name: &str, hash: i64) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO files (name, hash, old) VALUES (?, ?, 0)", params![name, hash])?;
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
    let labels: Vec<String> = serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default();
    let tags = labels.iter().filter_map(|l| tag(FolderKind::Other, l)).map(String::from).collect();
    Ok(Envelope { id: MailId { account: r.get(0)?, folder: r.get(1)?, uid: r.get(2)? }, flags: flags(r, 4)?, tags, ..e })
}

fn kind_written(kind: FolderKind) -> String { serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default() }

fn kind_read(s: &str) -> FolderKind { serde_json::from_value(s.into()).unwrap_or_default() }

#[cfg(test)]
mod tests;
