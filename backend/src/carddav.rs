//! The address books of a server (CardDAV, RFC 6352): found from its address,
//! listed, their cards read and written.

use crate::server::{Answer, Connect, Request};
use crate::{Error, Result};
use mince_core::contact::{is_safe, Book, CardServer};
use mince_core::site::same_site;
use roxmltree::{Document, Node};

/// Cards asked for at once.
const AT_ONCE: usize = 100;
/// Addresses followed one after the other.
const HOPS: usize = 5;

/// A card of a book; its `etag` changes with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Card { pub href: String, pub etag: String, pub text: String }

pub struct Client<'a> { network: &'a dyn Connect, server: String, login: String, password: String }

impl<'a> Client<'a> {
    pub fn new(network: &'a dyn Connect, server: &CardServer, password: &str) -> Self { Self { network, server: server.url.clone(), login: server.login.clone(), password: password.into() } }

    /// The answer to a request, wherever the server sends it; its address then.
    fn ask(&self, method: &str, url: &str, headers: &[(&str, &str)], body: &str) -> Result<(String, Answer)> {
        let mut url = url.to_string();
        for _ in 0..HOPS {
            // The password goes with it
            if !is_safe(&url) { return Err(Error::Config("error_contacts_not_encrypted")); }
            if !same_site(&self.server, &url) { return Err(Error::Config("error_contacts_elsewhere")); }
            let a = self.network.web(&Request { method, url: &url, login: &self.login, password: &self.password, headers, body })?;
            match a.status {
                200..=299 => return Ok((url, a)),
                301 | 302 | 303 | 307 | 308 if !a.location.is_empty() => url = join(&url, &a.location),
                401 => return Err(Error::Login(String::new())),
                404 | 410 => return Err(Error::NotFound),
                412 => return Err(Error::Config("error_contact_changed")),
                s => return Err(Error::Server(format!("{method} {s}"))),
            }
        }
        Err(Error::Server(format!("{method} {url}")))
    }

    fn find(&self, url: &str, depth: &str, wanted: &str) -> Result<(String, String)> {
        let body = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><d:propfind xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:carddav\"><d:prop>{wanted}</d:prop></d:propfind>");
        let (url, a) = self.ask("PROPFIND", url, &[("Depth", depth)], &body)?;
        Ok((url, a.body))
    }

    /// The address books of the user, found from `start`, which may be one of them. The
    /// others not told: that one alone.
    pub fn books(&self, start: &str) -> Result<Vec<Book>> {
        let (mut given, mut wrong) = (None, None);
        for url in [start.to_string(), join(start, "/.well-known/carddav")] {
            match self.books_from(&url, &mut given) {
                Ok(books) if books.is_empty() => {}
                Ok(mut books) => {
                    if let Some(b) = given.filter(|g: &Book| !books.iter().any(|b| b.url == g.url)) { books.insert(0, b); }
                    return Ok(books);
                }
                // Without an answer the others may be there: they are not to be forgotten
                Err(e @ Error::Network(_)) => return Err(e),
                Err(e @ (Error::NotFound | Error::Server(_))) => { wrong.get_or_insert(e); }
                Err(e) => if given.is_none() { return Err(e); },
            }
        }
        match (given, wrong) { (Some(b), _) => Ok(vec![b]), (None, Some(e)) => Err(e), _ => Ok(vec![]) }
    }

    /// The books of the user `url` leads to; `given`: the one at `url` itself.
    fn books_from(&self, url: &str, given: &mut Option<Book>) -> Result<Vec<Book>> {
        const WHERE: &str = "<d:resourcetype/><d:displayname/><d:current-user-principal/><c:addressbook-home-set/><d:current-user-privilege-set/>";
        let (url, xml) = self.find(url, "0", WHERE)?;
        let doc = read(&xml)?;
        if given.is_none() { *given = replies(&doc).iter().find_map(|r| r.book(&url)); }
        let home = match (link(&doc, "addressbook-home-set"), link(&doc, "current-user-principal")) {
            (Some(home), _) => Some(join(&url, &home)),
            (None, Some(me)) => {
                let (url, xml) = self.find(&join(&url, &me), "0", "<c:addressbook-home-set/>")?;
                link(&read(&xml)?, "addressbook-home-set").map(|h| join(&url, &h))
            }
            _ => None,
        };
        let Some(home) = home else { return Ok(vec![]) };
        let (url, xml) = self.find(&home, "1", WHERE)?;
        Ok(replies(&read(&xml)?).iter().filter_map(|r| r.book(&url)).collect())
    }

    /// The cards of a book, without their texts.
    pub fn list(&self, book: &str) -> Result<Vec<(String, String)>> {
        let (url, xml) = self.find(book, "1", "<d:resourcetype/><d:getetag/>")?;
        Ok(replies(&read(&xml)?).iter().filter(|r| r.prop("resourcetype").is_none_or(|t| !t.children().any(|c| c.has_tag_name((DAV, "collection")))))
            .map(|r| (join(&url, r.href), r.text("getetag"))).collect())
    }

    /// The cards `hrefs` of a book; those no longer there are left out.
    pub fn cards(&self, book: &str, hrefs: &[String]) -> Result<Vec<Card>> {
        let mut all = vec![];
        for some in hrefs.chunks(AT_ONCE) {
            let hrefs: String = some.iter().map(|h| format!("<d:href>{}</d:href>", mince_core::html::escape(path(h)))).collect();
            let body = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><c:addressbook-multiget xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:carddav\"><d:prop><d:getetag/><c:address-data/></d:prop>{hrefs}</c:addressbook-multiget>");
            let (url, a) = self.ask("REPORT", book, &[("Depth", "1")], &body)?;
            all.extend(replies(&read(&a.body)?).iter().map(|r| Card { href: join(&url, r.href), etag: r.text("getetag"), text: r.text("address-data") }).filter(|c| !c.text.is_empty()));
        }
        Ok(all)
    }

    /// A card written: a new one, or in the place of the one of this `etag`.
    pub fn put(&self, href: &str, etag: Option<&str>, card: &str) -> Result<()> {
        let only = match etag { None => Some(("If-None-Match", "*")), Some("") => None, Some(e) => Some(("If-Match", e)) };
        let headers: Vec<(&str, &str)> = [("Content-Type", "text/vcard; charset=utf-8")].into_iter().chain(only).collect();
        self.ask("PUT", href, &headers, card).map(|_| ())
    }

    pub fn delete(&self, href: &str, etag: &str) -> Result<()> {
        let only: &[(&str, &str)] = if etag.is_empty() { &[] } else { &[("If-Match", etag)] };
        match self.ask("DELETE", href, only, "") { Err(Error::NotFound) => Ok(()), r => r.map(|_| ()) }
    }
}

const DAV: &str = "DAV:";

fn read(xml: &str) -> Result<Document<'_>> { Document::parse(xml).map_err(|e| Error::Server(e.to_string())) }

/// The address inside the property `name`.
fn link(doc: &Document, name: &str) -> Option<String> {
    doc.descendants().find(|n| n.tag_name().name() == name)?.descendants().find(|n| n.has_tag_name((DAV, "href")))?.text().map(|t| t.trim().to_string())
}

/// What the server says of one address.
struct Reply<'a> { href: &'a str, props: Vec<Node<'a, 'a>> }

fn replies<'a>(doc: &'a Document<'a>) -> Vec<Reply<'a>> {
    doc.descendants().filter(|n| n.has_tag_name((DAV, "response"))).filter_map(|r| {
        let child = |n: Node<'a, 'a>, name: &str| n.children().find(|c| c.has_tag_name((DAV, name)));
        let good = r.children().filter(|n| n.has_tag_name((DAV, "propstat"))).filter(|p| child(*p, "status").and_then(|s| s.text()).is_some_and(|s| s.contains(" 200")));
        Some(Reply { href: child(r, "href")?.text()?.trim(), props: good.filter_map(|p| child(p, "prop")).flat_map(|p| p.children()).collect() })
    }).collect()
}

impl<'a> Reply<'a> {
    fn prop(&self, name: &str) -> Option<Node<'a, 'a>> { self.props.iter().find(|p| p.tag_name().name() == name).copied() }

    fn text(&self, name: &str) -> String { self.prop(name).and_then(|p| p.text()).unwrap_or_default().to_string() }

    fn book(&self, base: &str) -> Option<Book> {
        self.prop("resourcetype")?.children().find(|c| c.tag_name().name() == "addressbook")?;
        let url = join(base, self.href);
        let named = self.text("displayname").trim().to_string();
        let name = if named.is_empty() { url.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string() } else { named };
        // A server that does not say is asked when it comes to it
        let writable = self.prop("current-user-privilege-set").is_none_or(|p| p.descendants().any(|n| matches!(n.tag_name().name(), "write" | "write-content" | "bind" | "all")));
        Some(Book { url, name, writable })
    }
}

/// What comes after the server in an address.
fn path(url: &str) -> &str { url.split_once("://").map_or(url, |(_, rest)| rest.find('/').map_or("/", |i| &rest[i..])) }

/// The address `to` as it is meant on the page `base`.
pub fn join(base: &str, to: &str) -> String {
    if to.contains("://") { return to.into(); }
    let origin = &base[..base.len() - if path(base) == "/" && !base.ends_with('/') { 0 } else { path(base).len() }];
    if to.starts_with('/') { return format!("{origin}{to}"); }
    let folder = path(base).rsplit_once('/').map_or("", |(f, _)| f);
    format!("{origin}{folder}/{to}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Fake;

    #[test]
    fn addresses_joined() {
        for (base, to, whole) in [("https://h", "/a", "https://h/a"), ("https://h/", "a", "https://h/a"), ("https://h:8/x/y", "/a/b", "https://h:8/a/b"), ("https://h/x/y", "b", "https://h/x/b"), ("https://h/x/", "b", "https://h/x/b"), ("https://h/x", "https://i/z", "https://i/z")] { assert_eq!(join(base, to), whole); }
        assert_eq!((path("https://h"), path("https://h/a?b")), ("/", "/a?b"));
    }

    fn books(fake: &Fake, start: &str, password: &str) -> Result<Vec<Book>> { Client::new(fake, &CardServer::typed(start, "me"), password).books(start) }

    #[test]
    fn books_found_from_wherever() {
        let fake = Fake::new();
        // The root sends on, the principal names the home, the home holds the books
        for start in ["https://dav.org", "https://dav.org/principals/me/", "https://dav.org/books/me/nothing"] {
            let found = books(&fake, start, "secret").unwrap();
            assert_eq!(found.iter().map(|b| (b.url.as_str(), b.name.as_str(), b.writable)).collect::<Vec<_>>(), [("https://dav.org/books/me/main/", "Mine & co", true), ("https://dav.org/books/me/team/", "team", false)], "{start}");
        }
        // One of them leads to the others; alone when the server does not tell them
        assert_eq!(books(&fake, "https://dav.org/books/me/main", "secret").unwrap().len(), 2);
        fake.world().pages.insert("https://dav.org/.well-known/carddav".into(), "https://elsewhere.org/".into());
        assert_eq!(books(&fake, "https://dav.org/books/me/team/", "secret").unwrap().iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["team"]);
        assert!(matches!(books(&fake, "https://dav.org", "wrong"), Err(Error::Login(_))));
        assert_eq!(books(&fake, "http://dav.org", "secret"), Err(Error::Config("error_contacts_not_encrypted")));
        assert!(books(&fake, "https://elsewhere.org", "secret").is_err());
    }

    #[test]
    fn a_password_is_never_sent_in_clear() {
        let fake = Fake::new();
        fake.world().pages.insert("https://moved.org".into(), "http://dav.org/".into());
        assert_eq!(books(&fake, "https://moved.org", "secret"), Err(Error::Config("error_contacts_not_encrypted")));
        // Nor to the server of someone else
        fake.world().pages.insert("https://away.org".into(), "https://dav.org/".into());
        assert_eq!(books(&fake, "https://away.org", "secret"), Err(Error::Config("error_contacts_elsewhere")));
        fake.world().pages.insert("https://round.org".into(), "https://round.org".into());
        assert!(matches!(books(&fake, "https://round.org", "secret"), Err(Error::Server(_))));
    }
}
