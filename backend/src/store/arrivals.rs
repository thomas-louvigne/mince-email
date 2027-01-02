//! The mails that arrived in an inbox and that the rules have not seen yet. They wait in the
//! cache: the network, or the program, may stop before the rules are done with them.

use super::{Print, Store};
use crate::Result;
use mince_core::mail::{Envelope, MailId};
use rusqlite::{params, Connection, OptionalExtension};

/// The mails put in an inbox, or taken out of it, by the user or a rule: no longer for the rules.
// shortcut: never emptied while the account is there, about 100 bytes a mail; to forget the old ones, keep their date.
pub(super) const TABLES: &str = "CREATE TABLE IF NOT EXISTS settled (account TEXT, mail TEXT, PRIMARY KEY (account, mail)) WITHOUT ROWID;";

/// What a cache made before lacks: the mails it has are no news.
pub(super) const UPGRADE: &str = "
ALTER TABLE mails ADD COLUMN arrived INTEGER DEFAULT 0;
ALTER TABLE folders ADD COLUMN last INTEGER;
UPDATE folders SET last = (SELECT coalesce(max(uid), 0) FROM mails m WHERE m.account = folders.account AND m.folder = folders.name) WHERE validity != 0;
";

fn name(p: &Print) -> String { format!("{} {} {}", p.0, p.1, p.2) }

/// Whether the mail `e`, of this size, is new in an inbox, and not put there by the user.
pub(super) fn arrives(db: &Connection, e: &Envelope, size: usize) -> Result<bool> {
    let print = name(&Print(e.message_id.clone(), e.date, size as i64));
    Ok(db.prepare_cached("SELECT 1 FROM folders WHERE account = ?1 AND name = ?2 AND kind = 'inbox' AND last < ?3 AND NOT EXISTS (SELECT 1 FROM settled WHERE account = ?1 AND mail = ?4)")?
        .exists(params![e.id.account, e.id.folder, e.id.uid, print])?)
}

impl Store {
    /// The highest number `folder` ever had; none before it was whole here.
    pub fn last(&self, account: &str, folder: &str) -> Result<Option<u32>> {
        Ok(self.db().query_row("SELECT last FROM folders WHERE account = ? AND name = ?", [account, folder], |r| r.get(0)).optional()?.flatten())
    }

    pub fn set_last(&self, account: &str, folder: &str, uid: u32) -> Result<()> {
        self.db().execute("UPDATE folders SET last = max(coalesce(last, 0), ?) WHERE account = ? AND name = ?", params![uid, account, folder])?;
        Ok(())
    }

    /// The mails of `folder` the rules have not seen, the oldest first.
    pub fn arrivals(&self, account: &str, folder: &str) -> Result<Vec<MailId>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT uid FROM mails WHERE account = ? AND folder = ? AND arrived ORDER BY uid")?;
        Ok(q.query_map([account, folder], |r| Ok(MailId { account: account.into(), folder: folder.into(), uid: r.get(0)? }))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The rules are done with these mails.
    pub fn seen_by_rules(&self, ids: &[MailId]) -> Result<()> {
        let db = self.db();
        let mut q = db.prepare_cached("UPDATE mails SET arrived = 0 WHERE account = ? AND folder = ? AND uid = ?")?;
        for id in ids { q.execute(params![id.account, id.folder, id.uid])?; }
        Ok(())
    }

    /// The mail is no longer for the rules, wherever it goes.
    pub fn settle(&self, id: &MailId) -> Result<()> {
        let Some(print) = self.print(id)? else { return Ok(()) };
        self.db().execute("INSERT OR IGNORE INTO settled VALUES (?, ?)", params![id.account, name(&print)])?;
        Ok(())
    }

    pub(super) fn forget_settled(&self, account: &str) -> Result<()> { self.db().execute("DELETE FROM settled WHERE account = ?", [account])?; Ok(()) }
}
