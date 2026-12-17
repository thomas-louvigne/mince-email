//! The mail server of an account (IMAP). `Server` is what the rest of the
//! program asks of it, so that it is tested without a network.

use crate::{Error, Result};
use imap::extensions::idle::{SetReadTimeout, WaitOutcome};
use imap::types::Flag as ImapFlag;
use imap::{ClientBuilder, Connection, ConnectionMode, Session};
use mince_core::account::{Account, Security};
use mince_core::mail::Flags;
use std::collections::BTreeMap;
use std::time::Duration;

/// A folder as the server lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteFolder {
    pub name: String,
    /// `\Sent`, `\Trash`…
    pub attributes: Vec<String>,
    /// What stands between its name and those of the folders it holds.
    pub sign: Option<char>,
}

/// What a folder holds: its mails by number, with their flags.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoteState {
    /// When it changes, the numbers known no longer mean anything.
    pub validity: u32,
    pub flags: BTreeMap<u32, Flags>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag { Seen, Starred, Answered }

impl Flag {
    pub fn set(self, flags: &mut Flags, on: bool) {
        *match self { Flag::Seen => &mut flags.seen, Flag::Starred => &mut flags.starred, Flag::Answered => &mut flags.answered } = on;
    }

    fn imap(self) -> &'static str {
        match self { Flag::Seen => "\\Seen", Flag::Starred => "\\Flagged", Flag::Answered => "\\Answered" }
    }
}

/// A connection to a mail server, logged in.
pub trait Server: Send {
    fn folders(&mut self) -> Result<Vec<RemoteFolder>>;
    fn state(&mut self, folder: &str) -> Result<RemoteState>;
    /// The `validity` of its state alone.
    fn validity(&mut self, folder: &str) -> Result<u32>;
    /// The messages `uids`; those no longer there are left out.
    fn fetch(&mut self, folder: &str, uids: &[u32]) -> Result<Vec<(u32, Vec<u8>)>>;
    // Of the mails `uids`, those no longer there are left out too
    fn set_flag(&mut self, folder: &str, uids: &[u32], flag: Flag, on: bool) -> Result<()>;
    /// What the spam filter of the server learns from: these mails are spam, or are not.
    fn judge(&mut self, folder: &str, uids: &[u32], spam: bool) -> Result<()>;
    fn move_to(&mut self, folder: &str, uids: &[u32], to: &str) -> Result<()>;
    /// Put in `to` as well.
    fn copy(&mut self, folder: &str, uids: &[u32], to: &str) -> Result<()>;
    /// Deleted for good.
    fn delete(&mut self, folder: &str, uids: &[u32]) -> Result<()>;
    /// The folder under another name, with those it holds.
    fn rename(&mut self, folder: &str, to: &str) -> Result<()>;
    /// The folder deleted, with the mails still in it.
    fn remove(&mut self, folder: &str) -> Result<()>;
    /// What stands between a folder and those it holds.
    fn sign(&mut self) -> Result<String>;
    /// A new folder, in another or not; the names as servers write them.
    fn create(&mut self, parent: Option<&str>, name: &str) -> Result<()>;
    /// A message added, already read.
    fn append(&mut self, folder: &str, raw: &[u8]) -> Result<()>;
    /// Until something changes in the folder, or `timeout`.
    fn wait(&mut self, folder: &str, timeout: Duration) -> Result<()>;
}

/// What is asked of a web server, under a login.
pub struct Request<'a> { pub method: &'a str, pub url: &'a str, pub login: &'a str, pub password: &'a str, pub headers: &'a [(&'a str, &'a str)], pub body: &'a str }

/// What it answers; `location`: where it sends to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer { pub status: u16, pub location: String, pub body: String }

/// Opens the connections of the accounts.
pub trait Connect: Send + Sync {
    fn server(&self, account: &Account, password: &str) -> Result<Box<dyn Server>>;
    fn send(&self, account: &Account, password: &str, message: &lettre::Message) -> Result<()>;
    /// The server that sends for `account` tried, nothing sent.
    fn check_sending(&self, account: &Account, password: &str) -> Result<()>;
    /// The text at `url`, if there is one.
    fn page(&self, url: &str) -> Option<String>;
    /// A request, whatever its status; where it sends to is not followed.
    fn web(&self, request: &Request) -> Result<Answer>;
    /// Whether a server listens there.
    fn answers(&self, host: &str, port: u16) -> bool;
}

/// The real servers.
pub struct Network;

/// A server that stays silent longer is given up.
const TIMEOUT: Duration = Duration::from_secs(60);
/// The same while the servers of an address are looked for.
const SOON: Duration = Duration::from_secs(6);

impl Connect for Network {
    fn server(&self, account: &Account, password: &str) -> Result<Box<dyn Server>> {
        let s = &account.imap;
        if !s.is_safe() { return Err(Error::Config("account_not_encrypted")); }
        let mode = match s.security { Security::Tls => ConnectionMode::Tls, Security::StartTls => ConnectionMode::StartTls, Security::None => ConnectionMode::Plaintext };
        let mut stream = ClientBuilder::new(s.host.as_str(), s.port).mode(mode).connect()?.into_inner()?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        let session = imap::Client::new(stream).login(account.login(), password).map_err(|(e, _)| match e {
            imap::Error::No(no) => Error::Login(no.information),
            e => e.into(),
        })?;
        Ok(Box::new(Imap { session, selected: None }))
    }

    fn send(&self, account: &Account, password: &str, message: &lettre::Message) -> Result<()> { crate::smtp::send(account, password, message) }

    fn check_sending(&self, account: &Account, password: &str) -> Result<()> { crate::smtp::check(account, password) }

    fn page(&self, url: &str) -> Option<String> {
        let agent: ureq::Agent = ureq::Agent::config_builder().https_only(true).timeout_global(Some(SOON)).build().into();
        // The DNS service answers nothing else
        let wanted = if url.contains("/dns-query?") { "application/dns-json" } else { "*/*" };
        agent.get(url).header("accept", wanted).call().ok()?.body_mut().with_config().limit(1 << 18).read_to_string().ok()
    }

    fn web(&self, r: &Request) -> Result<Answer> {
        use base64::{prelude::BASE64_STANDARD, Engine};
        let network = |e: ureq::Error| Error::Network(e.to_string());
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).max_redirects(0).max_redirects_will_error(false).http_status_as_error(false).allow_non_standard_methods(true).build().into();
        let login = format!("Basic {}", BASE64_STANDARD.encode(format!("{}:{}", r.login, r.password)));
        let mut request = ureq::http::Request::builder().method(r.method).uri(r.url).header("Authorization", login).header("User-Agent", "Mince Email");
        if !r.body.is_empty() && !r.headers.iter().any(|(n, _)| *n == "Content-Type") { request = request.header("Content-Type", "application/xml; charset=utf-8"); }
        for (name, value) in r.headers { request = request.header(*name, *value); }
        let wrong = |e: ureq::http::Error| Error::Network(e.to_string());
        let mut a = if r.body.is_empty() { agent.run(request.body(()).map_err(wrong)?) } else { agent.run(request.body(r.body).map_err(wrong)?) }.map_err(network)?;
        let location = a.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or_default().to_string();
        // A hundred cards, each with its photo
        Ok(Answer { status: a.status().as_u16(), location, body: a.body_mut().with_config().limit(1 << 28).read_to_string().map_err(network)? })
    }

    fn answers(&self, host: &str, port: u16) -> bool {
        use std::net::{TcpStream, ToSocketAddrs};
        (host, port).to_socket_addrs().is_ok_and(|mut all| all.any(|a| TcpStream::connect_timeout(&a, SOON / 2).is_ok()))
    }
}

struct Imap {
    session: Session<Connection>,
    /// The folder open, and the number of its mails.
    selected: Option<(String, u32, u32)>,
}

impl Imap {
    fn select(&mut self, folder: &str) -> Result<()> {
        if self.selected.as_ref().is_some_and(|(f, ..)| f == folder) { return Ok(()); }
        self.reselect(folder)
    }

    fn reselect(&mut self, folder: &str) -> Result<()> {
        let m = self.session.select(folder)?;
        self.selected = Some((folder.into(), m.uid_validity.unwrap_or(0), m.exists));
        Ok(())
    }

    fn has(&mut self, capability: &str) -> Result<bool> { Ok(self.session.capabilities()?.has_str(capability)) }
}

impl Server for Imap {
    fn folders(&mut self) -> Result<Vec<RemoteFolder>> {
        let names = self.session.list(None, Some("*"))?;
        Ok(names.iter().map(|n| RemoteFolder { name: n.name().into(), attributes: n.attributes().iter().map(attribute).collect(), sign: n.delimiter().and_then(|d| d.chars().next()) })
            .filter(|f| !f.attributes.iter().any(|a| a.eq_ignore_ascii_case("\\Noselect") || a.eq_ignore_ascii_case("\\NonExistent"))).collect())
    }

    fn state(&mut self, folder: &str) -> Result<RemoteState> {
        self.reselect(folder)?;
        let (validity, exists) = self.selected.as_ref().map_or((0, 0), |(_, v, e)| (*v, *e));
        let mut flags = BTreeMap::new();
        if exists > 0 {
            for f in self.session.uid_fetch("1:*", "(UID FLAGS)")?.iter() {
                // One marked deleted, on a server that can't expunge it alone, is gone
                if let Some(uid) = f.uid && !f.flags().contains(&ImapFlag::Deleted) { flags.insert(uid, read_flags(f.flags())); }
            }
        }
        Ok(RemoteState { validity, flags })
    }

    fn validity(&mut self, folder: &str) -> Result<u32> {
        self.select(folder)?;
        Ok(self.selected.as_ref().map_or(0, |(_, v, _)| *v))
    }

    fn fetch(&mut self, folder: &str, uids: &[u32]) -> Result<Vec<(u32, Vec<u8>)>> {
        if uids.is_empty() { return Ok(vec![]); }
        self.select(folder)?;
        let set = list(uids);
        // PEEK: downloading a mail does not mark it read
        let found = self.session.uid_fetch(set, "(UID BODY.PEEK[])")?;
        Ok(found.iter().filter_map(|f| Some((f.uid?, f.body()?.to_vec()))).collect())
    }

    fn set_flag(&mut self, folder: &str, uids: &[u32], flag: Flag, on: bool) -> Result<()> {
        self.select(folder)?;
        for some in uids.chunks(AT_ONCE) { self.session.uid_store(list(some), format!("{}FLAGS ({})", if on { "+" } else { "-" }, flag.imap()))?; }
        Ok(())
    }

    fn judge(&mut self, folder: &str, uids: &[u32], spam: bool) -> Result<()> {
        self.select(folder)?;
        let (is, not) = if spam { ("$Junk", "$NotJunk") } else { ("$NotJunk", "$Junk") };
        for some in uids.chunks(AT_ONCE) {
            self.session.uid_store(list(some), format!("-FLAGS ({not})"))?;
            self.session.uid_store(list(some), format!("+FLAGS ({is})"))?;
        }
        Ok(())
    }

    fn move_to(&mut self, folder: &str, uids: &[u32], to: &str) -> Result<()> {
        self.select(folder)?;
        let moves = self.has("MOVE")?;
        for some in uids.chunks(AT_ONCE) {
            if moves { self.session.uid_mv(list(some), to)?; } else { self.copy(folder, some, to)?; self.delete(folder, some)?; }
        }
        Ok(())
    }

    fn copy(&mut self, folder: &str, uids: &[u32], to: &str) -> Result<()> {
        self.select(folder)?;
        // The library quotes the name everywhere but here
        for some in uids.chunks(AT_ONCE) { self.session.uid_copy(list(some), format!("\"{}\"", escaped(to)))?; }
        Ok(())
    }

    fn delete(&mut self, folder: &str, uids: &[u32]) -> Result<()> {
        self.select(folder)?;
        for some in uids.chunks(AT_ONCE) {
            self.session.uid_store(list(some), "+FLAGS (\\Deleted)")?;
            // Without UIDPLUS, expunging would also erase what other programs marked deleted
            if self.has("UIDPLUS")? { self.session.uid_expunge(list(some))?; }
        }
        Ok(())
    }

    fn sign(&mut self) -> Result<String> {
        // An empty name asks for it
        let sign = self.session.list(None, Some("\"\""))?.iter().next().and_then(|n| n.delimiter().map(String::from));
        sign.ok_or(Error::Config("error_no_subfolders"))
    }

    fn create(&mut self, parent: Option<&str>, name: &str) -> Result<()> {
        let folder = match parent {
            None => name.to_string(),
            Some(parent) => format!("{parent}{}{name}", self.sign()?),
        };
        let folder = folder.as_str();
        self.session.create(folder)?;
        // Other programs only show the folders subscribed to; a server without that still has it
        let _ = self.session.subscribe(folder);
        Ok(())
    }

    fn rename(&mut self, folder: &str, to: &str) -> Result<()> {
        // Out of it first: some servers refuse to touch the folder in use
        self.select("INBOX")?;
        self.session.rename(folder, to)?;
        let _ = self.session.unsubscribe(folder);
        let _ = self.session.subscribe(to);
        Ok(())
    }

    fn remove(&mut self, folder: &str) -> Result<()> {
        self.select("INBOX")?;
        self.session.delete(folder)?;
        let _ = self.session.unsubscribe(folder);
        Ok(())
    }

    fn append(&mut self, folder: &str, raw: &[u8]) -> Result<()> {
        self.session.append(&escaped(folder), raw).flag(ImapFlag::Seen).finish()?;
        Ok(())
    }

    fn wait(&mut self, folder: &str, timeout: Duration) -> Result<()> {
        self.select(folder)?;
        if !self.has("IDLE")? { std::thread::sleep(timeout); return Ok(()); }
        // Any answer is worth a look at the folder
        let _: WaitOutcome = self.session.idle().timeout(timeout).keepalive(false).wait_while(|_| false)?;
        Ok(())
    }
}

/// The mails named in one command: servers refuse lines too long.
const AT_ONCE: usize = 500;

fn list(uids: &[u32]) -> String { uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",") }

/// The name of a folder, to be put in quotes.
fn escaped(name: &str) -> String { name.replace('\\', "\\\\").replace('"', "\\\"") }

/// The attribute of a folder as the server writes it.
fn attribute(a: &imap_proto::NameAttribute) -> String {
    use imap_proto::NameAttribute as N;
    match a {
        N::NoSelect => "\\Noselect", N::Sent => "\\Sent", N::Drafts => "\\Drafts", N::Trash => "\\Trash",
        N::Junk => "\\Junk", N::Archive => "\\Archive", N::All => "\\All",
        N::Extension(s) => return s.to_string(),
        _ => "",
    }.to_string()
}

fn read_flags(flags: &[ImapFlag]) -> Flags {
    Flags { seen: flags.contains(&ImapFlag::Seen), starred: flags.contains(&ImapFlag::Flagged), answered: flags.contains(&ImapFlag::Answered) }
}

#[cfg(test)]
mod tests;
