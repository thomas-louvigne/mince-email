//! Messages and a mail server made up for the tests.

use crate::secrets::Secrets;
use crate::server::{Connect, Flag, RemoteFolder, RemoteState, Server};
use crate::{Error, Result};
use mince_core::account::Account;
use mince_core::mail::{Flags, MailId};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn id(uid: u32) -> MailId { MailId { account: "work".into(), folder: "INBOX".into(), uid } }

pub fn message(message_id: &str, subject: &str, body: &str) -> Vec<u8> {
    format!("From: Ann <ann@x.org>\r\nTo: me@x.org\r\nSubject: {subject}\r\nDate: Thu, 17 Dec 2026 11:20:00 +0100\r\n\
        Message-ID: {message_id}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{body}").into_bytes()
}

pub const MIXED: &[u8] = b"From: Ann <ann@x.org>\r\nTo: me@x.org\r\nCc: b@x.org, C <c@x.org>\r\nSubject: All\r\nMessage-ID: <m@x>\r\n\
References: <r1@x> <r2@x>\r\nIn-Reply-To: <r2@x>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=A\r\n\r\n\
--A\r\nContent-Type: multipart/related; boundary=R\r\n\r\n\
--R\r\nContent-Type: multipart/alternative; boundary=B\r\n\r\n--B\r\nContent-Type: text/plain\r\n\r\nHello\r\n\
--B\r\nContent-Type: text/html\r\n\r\n<p>Hello</p><script>x</script><img src=\"cid:pic\"><img src=\"https://tracker/1.gif\">\r\n--B--\r\n\
--R\r\nContent-Type: image/png\r\nContent-ID: <pic>\r\nContent-Transfer-Encoding: base64\r\n\r\naGk=\r\n--R--\r\n\
--A\r\nContent-Type: text/plain; name=\"notes.txt\"\r\nContent-Disposition: attachment; filename=\"notes.txt\"\r\n\r\nnote\r\n--A--\r\n";

/// What the server holds: for each folder, its mails by number.
#[derive(Default)]
pub struct World {
    pub folders: BTreeMap<String, BTreeMap<u32, (Flags, Vec<u8>)>>,
    pub validity: u32,
    pub sent: Vec<Vec<u8>>,
    /// The web, and the servers that listen.
    pub pages: BTreeMap<String, String>,
    pub open: Vec<(String, u16)>,
    /// The next connection fails.
    pub down: bool,
    /// How many messages were downloaded.
    pub fetched: usize,
}

impl World {
    pub fn put(&mut self, folder: &str, raw: Vec<u8>) -> u32 {
        let mails = self.folders.entry(folder.into()).or_default();
        let uid = mails.keys().last().map_or(1, |u| u + 1);
        mails.insert(uid, (Flags::default(), raw));
        uid
    }
}

/// A server in memory.
#[derive(Clone, Default)]
pub struct Fake(pub Arc<Mutex<World>>);

impl Fake {
    /// With the usual folders, empty.
    pub fn new() -> Self {
        let world = World { folders: ["INBOX", "Sent", "Trash", "Archive"].map(|f| (f.to_string(), BTreeMap::new())).into(), validity: 1, ..World::default() };
        Self(Arc::new(Mutex::new(world)))
    }

    pub fn world(&self) -> std::sync::MutexGuard<'_, World> { self.0.lock().unwrap() }
}

impl Connect for Fake {
    fn server(&self, _: &Account, password: &str) -> Result<Box<dyn Server>> {
        if password != "secret" { return Err(Error::Login("no".into())); }
        if self.world().down { return Err(Error::Network("down".into())); }
        Ok(Box::new(self.clone()))
    }

    fn send(&self, _: &Account, _: &str, message: &lettre::Message) -> Result<()> {
        if self.world().down { return Err(Error::Network("down".into())); }
        self.world().sent.push(message.formatted());
        Ok(())
    }

    fn page(&self, url: &str) -> Option<String> { self.world().pages.get(url).cloned() }

    fn answers(&self, host: &str, port: u16) -> bool { self.world().open.iter().any(|(h, p)| h == host && *p == port) }
}

impl Server for Fake {
    fn folders(&mut self) -> Result<Vec<RemoteFolder>> {
        Ok(self.world().folders.keys().map(|n| RemoteFolder { name: n.clone(), attributes: vec![] }).collect())
    }

    fn state(&mut self, folder: &str) -> Result<RemoteState> {
        let w = self.world();
        let mails = w.folders.get(folder).ok_or(Error::NotFound)?;
        Ok(RemoteState { validity: w.validity, flags: mails.iter().map(|(u, (f, _))| (*u, *f)).collect() })
    }

    fn fetch(&mut self, folder: &str, uids: &[u32]) -> Result<Vec<(u32, Vec<u8>)>> {
        let mut w = self.world();
        w.fetched += uids.len();
        let mails = w.folders.get(folder).ok_or(Error::NotFound)?;
        Ok(uids.iter().filter_map(|u| mails.get(u).map(|(_, raw)| (*u, raw.clone()))).collect())
    }

    fn set_flag(&mut self, folder: &str, uid: u32, flag: Flag, on: bool) -> Result<()> {
        let mut w = self.world();
        let (flags, _) = w.folders.get_mut(folder).and_then(|f| f.get_mut(&uid)).ok_or(Error::NotFound)?;
        flag.set(flags, on);
        Ok(())
    }

    fn move_to(&mut self, folder: &str, uid: u32, to: &str) -> Result<()> {
        let mut w = self.world();
        let (_, raw) = w.folders.get_mut(folder).and_then(|f| f.remove(&uid)).ok_or(Error::NotFound)?;
        w.put(to, raw);
        Ok(())
    }

    fn delete(&mut self, folder: &str, uid: u32) -> Result<()> {
        self.world().folders.get_mut(folder).and_then(|f| f.remove(&uid)).map(|_| ()).ok_or(Error::NotFound)
    }

    fn append(&mut self, folder: &str, raw: &[u8]) -> Result<()> { self.world().put(folder, raw.to_vec()); Ok(()) }

    fn wait(&mut self, _: &str, timeout: Duration) -> Result<()> { std::thread::sleep(timeout.min(Duration::from_millis(20))); Ok(()) }
}

/// Passwords in memory.
#[derive(Default)]
pub struct Memory(Mutex<BTreeMap<String, String>>);

impl Secrets for Memory {
    fn get(&self, account: &str) -> Result<String> { self.0.lock().unwrap().get(account).cloned().ok_or(Error::NoPassword) }
    fn set(&self, account: &str, password: &str) -> Result<()> { self.0.lock().unwrap().insert(account.into(), password.into()); Ok(()) }
    fn delete(&self, account: &str) -> Result<()> { self.0.lock().unwrap().remove(account); Ok(()) }
}
