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
    /// The messages `uids`; those no longer there are left out.
    fn fetch(&mut self, folder: &str, uids: &[u32]) -> Result<Vec<(u32, Vec<u8>)>>;
    fn set_flag(&mut self, folder: &str, uid: u32, flag: Flag, on: bool) -> Result<()>;
    fn move_to(&mut self, folder: &str, uid: u32, to: &str) -> Result<()>;
    /// Deleted for good.
    fn delete(&mut self, folder: &str, uid: u32) -> Result<()>;
    /// A message added, already read.
    fn append(&mut self, folder: &str, raw: &[u8]) -> Result<()>;
    /// Until something changes in the folder, or `timeout`.
    fn wait(&mut self, folder: &str, timeout: Duration) -> Result<()>;
}

/// Opens the connections of the accounts.
pub trait Connect: Send + Sync {
    fn server(&self, account: &Account, password: &str) -> Result<Box<dyn Server>>;
    fn send(&self, account: &Account, password: &str, message: &lettre::Message) -> Result<()>;
    /// The text at `url`, if there is one.
    fn page(&self, url: &str) -> Option<String>;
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

    fn page(&self, url: &str) -> Option<String> {
        let agent: ureq::Agent = ureq::Agent::config_builder().https_only(true).timeout_global(Some(SOON)).build().into();
        // The DNS service answers nothing else
        let wanted = if url.contains("/dns-query?") { "application/dns-json" } else { "*/*" };
        agent.get(url).header("accept", wanted).call().ok()?.body_mut().with_config().limit(1 << 18).read_to_string().ok()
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
        Ok(names.iter().map(|n| RemoteFolder { name: n.name().into(), attributes: n.attributes().iter().map(attribute).collect() })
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

    fn fetch(&mut self, folder: &str, uids: &[u32]) -> Result<Vec<(u32, Vec<u8>)>> {
        if uids.is_empty() { return Ok(vec![]); }
        self.select(folder)?;
        let set = uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        // PEEK: downloading a mail does not mark it read
        let found = self.session.uid_fetch(set, "(UID BODY.PEEK[])")?;
        Ok(found.iter().filter_map(|f| Some((f.uid?, f.body()?.to_vec()))).collect())
    }

    fn set_flag(&mut self, folder: &str, uid: u32, flag: Flag, on: bool) -> Result<()> {
        self.select(folder)?;
        self.session.uid_store(uid.to_string(), format!("{}FLAGS ({})", if on { "+" } else { "-" }, flag.imap()))?;
        Ok(())
    }

    fn move_to(&mut self, folder: &str, uid: u32, to: &str) -> Result<()> {
        self.select(folder)?;
        if self.has("MOVE")? { return Ok(self.session.uid_mv(uid.to_string(), to)?); }
        // The library quotes the name everywhere but here
        self.session.uid_copy(uid.to_string(), format!("\"{}\"", escaped(to)))?;
        self.delete(folder, uid)
    }

    fn delete(&mut self, folder: &str, uid: u32) -> Result<()> {
        self.select(folder)?;
        self.session.uid_store(uid.to_string(), "+FLAGS (\\Deleted)")?;
        // Without UIDPLUS, expunging would also erase what other programs marked deleted
        if self.has("UIDPLUS")? { self.session.uid_expunge(uid.to_string())?; }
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
