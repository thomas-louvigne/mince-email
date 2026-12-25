//! The contacts of a CSV file put in an address book, beside those there or in their place.
//! All or nothing: those of before are saved in a file, and go only once the others are written.

use super::{uid, NAME};
use crate::carddav::{join, Card, Client};
use crate::engine::{Engine, Event};
use crate::{Error, Result};
use mince_core::contact::{ImportFile, Imported};
use mince_core::vcard::csv::{read, Found};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Requests sent at the same time.
const TOGETHER: usize = 4;
/// Times a card is tried, with a longer wait each time: a server may ask to slow down.
const TRIES: u32 = 4;
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 1500 });
/// The progress is told every so many cards.
const STEP: usize = 25;

fn found(path: &Path) -> Result<(Vec<Found>, usize)> { read(&mince_core::csv::decode(&std::fs::read(path)?)).map_err(Error::Config) }

/// `work` done again while the server or the network fails; what is refused for good is not.
fn insist<T>(work: impl Fn() -> Result<T>) -> Result<T> {
    let mut tries = 1;
    loop {
        match work() {
            Err(Error::Network(_) | Error::Server(_)) if tries < TRIES => std::thread::sleep(WAIT * tries),
            r => return r,
        }
        tries += 1;
    }
}

impl Engine {
    /// What a file has, before it is imported.
    pub fn read_import(&self, path: &Path) -> Result<ImportFile> {
        let (all, without) = found(path)?;
        Ok(ImportFile { path: path.display().to_string(), count: all.len(), without })
    }

    /// The contacts of the file put in `book`; `replace`: those it had are taken away.
    pub fn import_contacts(&self, path: &Path, book: &str, replace: bool) -> Result<Imported> {
        let (new, _) = found(path)?;
        let done = self.on_server(|client| {
            if !self.store.books()?.iter().any(|b| b.writable && b.url == book) { return Err(Error::Config("error_book_locked")); }
            // Those there now, not when the cache was last filled
            self.bring_contacts(&self.settings().contacts, &self.card_password(&self.settings().contacts)?)?;
            let old = if replace { self.store.cards(book)? } else { vec![] };
            let backup = self.back_up(&old)?;
            let count = AtomicUsize::new(0);
            let all = new.len() + old.len();
            let step = || { let n = count.fetch_add(1, Ordering::Relaxed) + 1; if n.is_multiple_of(STEP) || n == all { self.tell(Event::Importing(n, all)); } };
            let folder = format!("{}/", book.trim_end_matches('/'));
            let cards: Vec<(String, String)> = new.iter().map(|c| { let uid = uid(); (join(&folder, &format!("{uid}.vcf")), c.card(&uid)) }).collect();
            let (written, wrong) = each(&cards, |(href, card)| { write(client, href, card)?; step(); Ok(()) });
            if let Some(e) = wrong {
                // One whose answer was lost may be there: all that was tried goes
                each_of_all(&written, |(href, _)| insist(|| client.delete(href, "")));
                return Err(e);
            }
            let kept = AtomicUsize::new(0);
            let (_, wrong) = each(&old, |c| {
                // One changed elsewhere meanwhile is not what was saved: it stays
                match insist(|| client.delete(&c.href, &c.etag)) { Err(Error::Config("error_contact_changed")) => { kept.fetch_add(1, Ordering::Relaxed); } r => r? }
                step();
                Ok(())
            });
            wrong.map_or(Ok(Imported { added: new.len(), removed: old.len() - kept.into_inner(), backup }), Err)
        });
        // What the server has now, whatever happened
        if let Err(e) = self.sync_contacts() { self.tell(Event::Failed(NAME.into(), e)); }
        done
    }

    /// The cards kept in a file that any program of contacts reads; where, or nothing when there are none.
    fn back_up(&self, cards: &[Card]) -> Result<String> {
        use std::io::Write;
        if cards.is_empty() { return Ok(String::new()); }
        let dir = self.downloads();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("contacts-{}.vcf", chrono::Local::now().format("%Y-%m-%d-%H%M%S%3f")));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
        for c in cards { writeln!(file, "{}\r", c.text.trim_end())?; }
        file.sync_all()?;
        Ok(path.display().to_string())
    }
}

/// A new card written; one refused because it is there already was, its answer lost.
fn write(client: &Client, href: &str, card: &str) -> Result<()> {
    let again = AtomicBool::new(false);
    insist(|| match client.put(href, None, card) {
        Err(Error::Config("error_contact_changed")) if again.load(Ordering::Relaxed) => Ok(()),
        r => { again.store(true, Ordering::Relaxed); r }
    })
}

/// `work` done on every one, several at the same time, until one fails: those tried, and the failure.
fn each<T: Sync>(all: &[T], work: impl Fn(&T) -> Result<()> + Sync) -> (Vec<&T>, Option<Error>) {
    let (next, wrong) = (AtomicUsize::new(0), Mutex::new(None));
    std::thread::scope(|s| for _ in 0..TOGETHER {
        s.spawn(|| while wrong.lock().unwrap_or_else(PoisonError::into_inner).is_none() {
            let Some(one) = all.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
            if let Err(e) = work(one) { wrong.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert(e); }
        });
    });
    let tried = next.into_inner().min(all.len());
    (all[..tried].iter().collect(), wrong.into_inner().unwrap_or_else(PoisonError::into_inner))
}

/// `work` done on every one, whatever fails.
fn each_of_all<T: Sync>(all: &[T], work: impl Fn(&T) -> Result<()> + Sync) { each(all, |one| { let _ = work(one); Ok(()) }); }
