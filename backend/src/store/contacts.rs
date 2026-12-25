//! The contacts in the cache: the cards as the server has them.

use super::Store;
use crate::carddav::Card;
use crate::Result;
use mince_core::contact::{Book, Contact, ContactId};
use mince_core::vcard;
use rusqlite::{params, OptionalExtension};

/// Made beside the others: a cache of before has its mails already.
pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS books (url TEXT PRIMARY KEY, name TEXT, writable INTEGER);
CREATE TABLE IF NOT EXISTS cards (book TEXT, href TEXT, etag TEXT, card TEXT, PRIMARY KEY (book, href));
";

impl Store {
    pub fn books(&self) -> Result<Vec<Book>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT url, name, writable FROM books ORDER BY rowid")?;
        Ok(q.query_map([], |r| Ok(Book { url: r.get(0)?, name: r.get(1)?, writable: r.get(2)? }))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The books as the server has them; the cards of those gone go too.
    pub fn set_books(&self, books: &[Book]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM books", [])?;
        for b in books { tx.execute("INSERT OR IGNORE INTO books VALUES (?, ?, ?)", params![b.url, b.name, b.writable])?; }
        tx.execute("DELETE FROM cards WHERE book NOT IN (SELECT url FROM books)", [])?;
        Ok(tx.commit()?)
    }

    pub fn contacts(&self) -> Result<Vec<Contact>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT book, href, card FROM cards")?;
        let cards = q.query_map([], |r| Ok((ContactId { book: r.get(0)?, href: r.get(1)? }, r.get::<_, String>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(cards.into_iter().filter_map(|(id, card)| vcard::read(id, &card)).collect())
    }

    /// The addresses of the cards of `book`, with their `etag`.
    pub fn etags(&self, book: &str) -> Result<Vec<(String, String)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT href, etag FROM cards WHERE book = ?")?;
        Ok(q.query_map([book], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The cards of `book` as the server has them.
    pub fn cards(&self, book: &str) -> Result<Vec<Card>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT href, etag, card FROM cards WHERE book = ? ORDER BY href")?;
        Ok(q.query_map([book], |r| Ok(Card { href: r.get(0)?, etag: r.get(1)?, text: r.get(2)? }))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn card(&self, id: &ContactId) -> Result<Option<Card>> {
        Ok(self.db().query_row("SELECT href, etag, card FROM cards WHERE book = ? AND href = ?", [&id.book, &id.href], |r| Ok(Card { href: r.get(0)?, etag: r.get(1)?, text: r.get(2)? })).optional()?)
    }

    /// Cards of `book` put in the cache, those `gone` taken out of it.
    pub fn change_cards(&self, book: &str, cards: &[Card], gone: &[String]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for c in cards { tx.execute("INSERT OR REPLACE INTO cards VALUES (?, ?, ?, ?)", params![book, c.href, c.etag, c.text])?; }
        for href in gone { tx.execute("DELETE FROM cards WHERE book = ? AND href = ?", [book, href])?; }
        Ok(tx.commit()?)
    }
}
