//! A server of address books in memory, as `sabre/dav` answers.

use crate::carddav::join;
use crate::server::{Answer, Request};
use roxmltree::Document;
use std::collections::BTreeMap;

/// The cards by address, each with the number of its changes.
pub type Cards = BTreeMap<String, (u32, String)>;

const BOOKS: [(&str, &str, &str); 2] = [("/books/me/main/", "Mine &amp; co", "<d:privilege><d:write/></d:privilege>"), ("/books/me/team/", "", "<d:privilege><d:read/></d:privilege>")];

fn answer(status: u16, body: String) -> Answer { Answer { status, location: String::new(), body } }

fn reply(href: &str, props: &str) -> String {
    format!("<d:response><d:href>{href}</d:href><d:propstat><d:prop>{props}</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>\
        <d:propstat><d:prop><d:getctag/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat></d:response>")
}

fn many(replies: &str) -> Answer { answer(207, format!("<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\" xmlns:card=\"urn:ietf:params:xml:ns:carddav\">{replies}</d:multistatus>")) }

pub fn ask(cards: &mut Cards, r: &Request) -> Answer {
    if (r.login, r.password) != ("me", "secret") { return answer(401, String::new()); }
    let Some(path) = r.url.strip_prefix("https://dav.org") else { return answer(404, String::new()) };
    let path = BOOKS.iter().map(|b| b.0).find(|b| b.trim_end_matches('/') == path).unwrap_or(path);
    let header = |name: &str| r.headers.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
    let book = |b: &(&str, &str, &str)| reply(b.0, &format!("<d:resourcetype><d:collection/><card:addressbook/></d:resourcetype><d:displayname>{}</d:displayname><d:current-user-privilege-set>{}</d:current-user-privilege-set>", b.1, b.2));
    let etag = |n: u32| format!("\"{n}\"");
    match (r.method, path) {
        ("PROPFIND", "/.well-known/carddav") => Answer { status: 302, location: "/".into(), body: String::new() },
        ("PROPFIND", "" | "/") => many(&reply("/", "<d:resourcetype><d:collection/></d:resourcetype><d:current-user-principal><d:href>/principals/me/</d:href></d:current-user-principal>")),
        ("PROPFIND", "/principals/me/") => many(&reply(path, "<card:addressbook-home-set><d:href>/books/me/</d:href></card:addressbook-home-set>")),
        ("PROPFIND", "/books/me/") => many(&(reply(path, "<d:resourcetype><d:collection/></d:resourcetype>") + &BOOKS.iter().map(book).collect::<String>())),
        ("PROPFIND", _) if BOOKS.iter().any(|b| b.0 == path) => {
            let inside = if header("Depth") == Some("0") { String::new() } else { cards.iter().filter(|(h, _)| h.starts_with(path)).map(|(h, (n, _))| reply(h, &format!("<d:resourcetype/><d:getetag>{}</d:getetag>", etag(*n)))).collect() };
            many(&(BOOKS.iter().filter(|b| b.0 == path).map(book).collect::<String>() + &inside))
        }
        ("REPORT", _) => {
            let asked = Document::parse(r.body).unwrap();
            many(&asked.descendants().filter(|n| n.has_tag_name("href")).filter_map(|n| n.text()).filter_map(|h| cards.get(h).map(|(n, card)| reply(h, &format!("<d:getetag>{}</d:getetag><card:address-data>{}</card:address-data>", etag(*n), mince_core::html::escape(card))))).collect::<String>())
        }
        ("PUT" | "DELETE", _) if !path.starts_with(BOOKS[0].0) => answer(403, String::new()),
        ("PUT", _) if r.body.contains("REFUSED") => answer(415, String::new()),
        ("PUT", _) => {
            let known = cards.get(path).map(|(n, _)| *n);
            if header("If-None-Match").is_some() && known.is_some() || header("If-Match").is_some_and(|e| known.map(etag).as_deref() != Some(e)) { return answer(412, String::new()); }
            cards.insert(join("", path), (known.unwrap_or(0) + 1, r.body.to_string()));
            answer(201, String::new())
        }
        ("DELETE", _) => match cards.get(path).map(|(n, _)| etag(*n)) {
            None => answer(404, String::new()),
            Some(e) if header("If-Match").is_some_and(|h| h != e) => answer(412, String::new()),
            _ => { cards.remove(path); answer(204, String::new()) }
        },
        _ => answer(404, String::new()),
    }
}
