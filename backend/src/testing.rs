//! Messages and a mail server made up for the tests.

use crate::secrets::Secrets;
use crate::server::{Answer, Connect, Request, Flag, RemoteFolder, RemoteState, Server};
use crate::{Error, Result};
use mince_core::account::Account;
use mince_core::mail::{Flags, MailId};
mod dav;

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

/// A PDF of one page, 100 by 200, a black square of 20 in its bottom left corner.
pub const PDF: &[u8] = b"%PDF-1.4
1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj
2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj
3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200]/Contents 4 0 R/Resources<<>>>> endobj
4 0 obj <</Length 19>> stream
0 g 0 0 20 20 re f

endstream endobj
trailer <</Root 1 0 R/Size 5>>
%%EOF
";

/// A PNG of this size, green.
pub fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(width, height, image::Rgb([0, 200, 0])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// A mail `Photos` with an image, a PDF sent without its type, a broken image and a text.
pub fn pictures() -> Vec<u8> {
    use base64::Engine;
    let part = |name: &str, mime: &str, content: &[u8]| format!("--P\r\nContent-Type: {mime}; name=\"{name}\"\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
        base64::engine::general_purpose::STANDARD.encode(content));
    let parts = [part("sea.png", "image/png", &picture(40, 20)), part("bill.pdf", "application/octet-stream", PDF), part("torn.png", "image/png", b"torn"), part("read.txt", "text/plain", b"read")].concat();
    format!("From: Ann <ann@x.org>\r\nTo: me@x.org\r\nSubject: Photos\r\nDate: Thu, 17 Dec 2026 11:20:00 +0100\r\nMessage-ID: <p@x>\r\nMIME-Version: 1.0\r\n\
        Content-Type: multipart/mixed; boundary=P\r\n\r\n--P\r\nContent-Type: text/plain\r\n\r\nLook\r\n{parts}--P--\r\n").into_bytes()
}

/// What the server holds: for each folder, its mails by number.
#[derive(Default)]
pub struct World {
    pub folders: BTreeMap<String, BTreeMap<u32, (Flags, Vec<u8>)>>,
    /// The last number given in each.
    last: BTreeMap<String, u32>,
    pub validity: u32,
    pub sent: Vec<Vec<u8>>,
    /// The web, and the servers that listen.
    pub pages: BTreeMap<String, String>,
    pub open: Vec<(String, u16)>,
    /// The address books of `https://dav.org`.
    pub cards: dav::Cards,
    /// What the spam filter was told: the folder of the mails, and whether they are spam.
    pub judged: Vec<(String, bool)>,
    /// The next connection fails.
    pub down: bool,
    /// How many messages were downloaded.
    pub fetched: usize,
}

impl World {
    pub fn put(&mut self, folder: &str, raw: Vec<u8>) -> u32 {
        let mails = self.folders.entry(folder.into()).or_default();
        // A number is never given twice, even once its mail is gone
        let last = self.last.entry(folder.into()).or_default();
        let uid = mails.keys().last().map_or(1, |u| u + 1).max(*last + 1);
        *last = uid;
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

    fn check_sending(&self, account: &Account, password: &str) -> Result<()> { self.server(account, password).map(|_| ()) }

    fn page(&self, url: &str) -> Option<String> { self.world().pages.get(url).cloned() }

    fn web(&self, r: &Request) -> Result<Answer> {
        let w = &mut *self.world();
        if w.down { return Err(Error::Network("down".into())); }
        // A page here is an address it was moved to
        if let Some(to) = w.pages.get(r.url) { return Ok(Answer { status: 302, location: to.clone(), body: String::new() }); }
        Ok(dav::ask(&mut w.cards, r))
    }

    fn answers(&self, host: &str, port: u16) -> bool { self.world().open.iter().any(|(h, p)| h == host && *p == port) }
}

impl Server for Fake {
    fn folders(&mut self) -> Result<Vec<RemoteFolder>> {
        Ok(self.world().folders.keys().map(|n| RemoteFolder { name: n.clone(), attributes: vec![], sign: Some('.') }).collect())
    }

    fn state(&mut self, folder: &str) -> Result<RemoteState> {
        let w = self.world();
        let mails = w.folders.get(folder).ok_or(Error::NotFound)?;
        Ok(RemoteState { validity: w.validity, flags: mails.iter().map(|(u, (f, _))| (*u, *f)).collect() })
    }

    fn validity(&mut self, _: &str) -> Result<u32> { Ok(self.world().validity) }

    fn fetch(&mut self, folder: &str, uids: &[u32]) -> Result<Vec<(u32, Vec<u8>)>> {
        let mut w = self.world();
        w.fetched += uids.len();
        let mails = w.folders.get(folder).ok_or(Error::NotFound)?;
        Ok(uids.iter().filter_map(|u| mails.get(u).map(|(_, raw)| (*u, raw.clone()))).collect())
    }

    fn set_flag(&mut self, folder: &str, uids: &[u32], flag: Flag, on: bool) -> Result<()> {
        let mut w = self.world();
        let mails = w.folders.get_mut(folder).ok_or(Error::NotFound)?;
        for u in uids { if let Some((flags, _)) = mails.get_mut(u) { flag.set(flags, on); } }
        Ok(())
    }

    fn judge(&mut self, folder: &str, _: &[u32], spam: bool) -> Result<()> { self.world().judged.push((folder.into(), spam)); Ok(()) }

    fn move_to(&mut self, folder: &str, uids: &[u32], to: &str) -> Result<()> {
        self.copy(folder, uids, to)?;
        self.delete(folder, uids)
    }

    fn copy(&mut self, folder: &str, uids: &[u32], to: &str) -> Result<()> {
        let mut w = self.world();
        if !w.folders.contains_key(to) { return Err(Error::Server("no such folder".into())); }
        let mails: Vec<_> = { let from = w.folders.get(folder).ok_or(Error::NotFound)?; uids.iter().filter_map(|u| from.get(u).cloned()).collect() };
        for (flags, raw) in mails {
            let uid = w.put(to, raw);
            if let Some(m) = w.folders.get_mut(to).and_then(|f| f.get_mut(&uid)) { m.0 = flags; }
        }
        Ok(())
    }

    fn delete(&mut self, folder: &str, uids: &[u32]) -> Result<()> {
        self.world().folders.get_mut(folder).ok_or(Error::NotFound)?.retain(|u, _| !uids.contains(u));
        Ok(())
    }

    fn sign(&mut self) -> Result<String> { Ok(".".into()) }

    fn create(&mut self, parent: Option<&str>, name: &str) -> Result<()> { self.world().folders.insert(parent.map_or(name.into(), |p| format!("{p}.{name}")), BTreeMap::new()); Ok(()) }

    fn rename(&mut self, folder: &str, to: &str) -> Result<()> {
        let mut w = self.world();
        let all = std::mem::take(&mut w.folders);
        let new = |n: String| if n == folder || n.starts_with(&format!("{folder}.")) { format!("{to}{}", &n[folder.len()..]) } else { n };
        w.folders = all.into_iter().map(|(n, mails)| (new(n), mails)).collect();
        Ok(())
    }

    fn remove(&mut self, folder: &str) -> Result<()> { self.world().folders.remove(folder).map(|_| ()).ok_or(Error::NotFound) }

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
