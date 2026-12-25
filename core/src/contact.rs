//! The contacts of the address books: what is shown of them, what is typed, the search.

use crate::account::{mailboxes, Account};
use crate::mail::{parse_addresses, Address};
use crate::names::fold;
use serde::{Deserialize, Serialize};

pub mod birthday;
pub mod label_field;
pub mod labels;
pub mod sender;
pub mod suggest;

/// The server of the address books (CardDAV), in `settings.yaml`. Its password is in the keyring,
/// or is that of its mail account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardServer {
    pub url: String,
    pub login: String,
    /// The name of the mail account it goes with.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
}

impl CardServer {
    pub fn is_set(&self) -> bool { !self.url.is_empty() }

    /// As typed: the scheme may be left out.
    pub fn typed(url: &str, login: &str) -> Self {
        let url = url.trim();
        Self { url: if url.is_empty() || url.contains("://") { url.into() } else { format!("https://{url}") }, login: login.trim().into(), account: String::new() }
    }

    /// As typed in the mail account `a`, whose login it has when none is given; no address: no server.
    pub fn typed_in(a: &Account, url: &str, login: &str) -> Self {
        if url.trim().is_empty() { return Self::default(); }
        Self { account: a.name.clone(), ..Self::typed(url, if login.trim().is_empty() { a.login() } else { login }) }
    }

    /// The account it is set in. One written before it was kept: that of its login, else the first.
    pub fn owner<'a>(&self, accounts: &'a [Account]) -> Option<&'a Account> {
        if !self.is_set() { return None; }
        let find = |fits: &dyn Fn(&Account) -> bool| mailboxes(accounts).find(|a| fits(a));
        find(&|a| a.name == self.account).or_else(|| find(&|a| a.login() == self.login)).or_else(|| find(&|_| true))
    }

    /// The server of the contacts that goes with the mail account `a`, with the login of its
    /// mails. Nothing known: the server of its mails itself, which has the password already.
    pub fn of(a: &Account) -> Option<Self> {
        if let Some(url) = provider(a) { return Some(Self::typed_in(a, url, "")); }
        (!a.imap.host.is_empty() && !a.is_known() && a.note().is_none()).then(|| Self::typed_in(a, &a.imap.host, ""))
    }

    /// Whether the provider of `a` is known to have contacts.
    pub fn is_sure(a: &Account) -> bool { provider(a).is_some() }

    /// What the settings of `a` propose: its server when it can be told, and the login of its mails.
    pub fn proposed(a: &Account) -> Self { Self::of(a).unwrap_or_else(|| Self { login: a.login().into(), ..Self::default() }) }
}

/// The server of the contacts of a provider, told by that of its mails.
fn provider(a: &Account) -> Option<&'static str> {
    const ALL: [(&str, &str); 3] = [("infomaniak.com", "sync.infomaniak.com"), ("fastmail.com", "carddav.fastmail.com"), ("mail.me.com", "contacts.icloud.com")];
    ALL.into_iter().find(|(domain, _)| a.imap.host == *domain || a.imap.host.ends_with(&format!(".{domain}"))).map(|(_, url)| url)
}

/// Whether a password may be sent to `url`: encrypted, or on this computer.
pub fn is_safe(url: &str) -> bool {
    if url.starts_with("https://") { return true; }
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let place = rest.split(['/', '?', '#']).next().unwrap_or_default();
    ["localhost", "127.0.0.1"].iter().any(|h| place == *h || place.strip_prefix(h).is_some_and(|p| p.strip_prefix(':').is_some_and(|p| p.parse::<u16>().is_ok())))
}

/// The server an address names, without its port.
fn host(url: &str) -> String {
    let place = url.split_once("://").map_or(url, |(_, rest)| rest).split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let place = place.rsplit('@').next().unwrap_or_default();
    let port = place.rfind(':').filter(|at| place[at + 1..].chars().all(|c| c.is_ascii_digit()));
    place[..port.unwrap_or(place.len())].trim_end_matches('.').to_ascii_lowercase()
}

/// Whether the password of the server `known` may go to `url` too: the same server, or one of
/// the same domain, as the `p42-contacts.icloud.com` that `contacts.icloud.com` sends to.
// shortcut: the domains sold under (`co.uk`) are told by their length, not by the public list; to be read from it if a provider is refused or too much is let through
pub fn same_site(known: &str, url: &str) -> bool {
    let (a, b) = (host(known), host(url));
    let domain = |h: &str| -> Option<String> {
        let parts: Vec<&str> = h.rsplit('.').collect();
        let name = |p: &str| p.contains(|c: char| c.is_ascii_alphabetic());
        let long = if parts.len() > 1 && parts[0].len() == 2 && parts[1].len() <= 3 { 3 } else { 2 };
        (name(parts[0]) && parts.len() >= long).then(|| parts[..long].join("."))
    };
    a == b || domain(&a).is_some_and(|d| Some(d) == domain(&b))
}

/// An address book of the server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book { pub url: String, pub name: String, pub writable: bool }

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContactId { pub book: String, pub href: String }

/// A number, an address, with what it is: `home`, `work`, `cell`, or a name of the user's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Labeled { pub kind: String, pub value: String }

/// An address in its parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Place { pub street: String, pub code: String, pub city: String, pub region: String, pub country: String }

impl Place {
    /// The keys of the texts that name its parts, in their order.
    pub const NAMES: [&'static str; 5] = ["place_street", "place_code", "place_city", "place_region", "place_country"];

    pub fn parts(&self) -> [&str; 5] { [&self.street, &self.code, &self.city, &self.region, &self.country] }

    pub fn parts_mut(&mut self) -> [&mut String; 5] { [&mut self.street, &mut self.code, &mut self.city, &mut self.region, &mut self.country] }

    pub fn is_empty(&self) -> bool { self.parts().iter().all(|p| p.trim().is_empty()) }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Contact {
    pub id: ContactId,
    /// As it is shown.
    pub name: String,
    pub first: String,
    pub last: String,
    pub organization: String,
    pub emails: Vec<Labeled>,
    pub phones: Vec<Labeled>,
    pub addresses: Vec<Labeled>,
    pub birthday: String,
    pub note: String,
    #[serde(default)]
    pub nickname: String,
    /// What it does in its organization.
    #[serde(default)]
    pub job: String,
    #[serde(default)]
    pub websites: Vec<Labeled>,
    /// Its addresses again, in their parts.
    #[serde(default)]
    pub places: Vec<Place>,
    /// The groups the user put it in, on the server.
    #[serde(default)]
    pub labels: Vec<String>,
}

impl Contact {
    /// What names it, whatever it has.
    pub fn shown(&self) -> &str {
        [&self.name, &self.organization].into_iter().chain(self.emails.iter().chain(&self.phones).map(|l| &l.value)).find(|t| !t.is_empty()).map_or("", String::as_str)
    }

    /// Said under its name in the list.
    pub fn detail(&self) -> &str {
        let shown = self.shown();
        [&self.organization].into_iter().chain(self.emails.iter().chain(&self.phones).map(|l| &l.value)).find(|t| !t.is_empty() && *t != shown).map_or("", String::as_str)
    }

    /// Its address as the field of a mail wants it.
    pub fn recipient(&self, email: &str) -> String { Address::new(if self.shown() == email { "" } else { self.shown() }, email).to_string() }

    /// Whether every word of `typed` is somewhere in it; a number is found however it is spaced.
    pub fn fits(&self, typed: &str) -> bool {
        let digits = |t: &str| t.chars().filter(|c| c.is_ascii_digit()).collect::<String>();
        let number = digits(typed);
        if !number.is_empty() && typed.chars().all(|c| c.is_ascii_digit() || " +.-()/".contains(c)) && self.phones.iter().any(|p| digits(&p.value).contains(&number)) { return true; }
        let all = [&self.name, &self.organization, &self.note, &self.nickname, &self.job].into_iter().chain(self.emails.iter().chain(&self.phones).chain(&self.addresses).map(|l| &l.value)).chain(&self.labels).map(|t| fold(t)).collect::<Vec<_>>().join("\n");
        fold(typed).split_whitespace().all(|w| all.contains(w))
    }
}

/// In the order of the list.
pub fn sort(contacts: &mut [Contact]) { contacts.sort_by_cached_key(|c| (fold(c.shown()), c.id.href.clone())); }

/// A contact as it is typed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typed {
    pub first: String,
    pub last: String,
    pub organization: String,
    /// Separated by commas.
    pub emails: String,
    pub phones: String,
    pub nickname: String,
    pub job: String,
    pub websites: String,
    /// As `birthday` reads it.
    pub birthday: String,
    /// In the order of those of the card; one emptied is taken away.
    pub places: Vec<Place>,
    /// As `label_field` writes them.
    pub labels: String,
    pub note: String,
}

/// The pieces of a field that holds several.
pub fn pieces(field: &str) -> Vec<String> { field.split([',', ';', '\n']).map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect() }

impl Typed {
    pub fn of(c: &Contact) -> Self {
        let join = |all: &[Labeled]| all.iter().map(|l| l.value.as_str()).collect::<Vec<_>>().join(", ");
        Self { first: c.first.clone(), last: c.last.clone(), organization: c.organization.clone(), emails: join(&c.emails), phones: join(&c.phones), nickname: c.nickname.clone(), job: c.job.clone(), websites: join(&c.websites), birthday: c.birthday.clone(), places: c.places.clone(), labels: label_field::joined(&c.labels), note: c.note.clone() }
    }

    /// What is wrong with it, as the key of its text.
    pub fn check(&self) -> Result<(), &'static str> { self.check_from(&Self::default()) }

    /// The same for what was `was`: a birthday the card had is left as it is.
    pub fn check_from(&self, was: &Self) -> Result<(), &'static str> {
        if [&self.first, &self.last, &self.organization, &self.emails, &self.phones].iter().all(|f| f.trim().is_empty()) { return Err("error_contact_empty"); }
        if pieces(&self.emails).iter().any(|e| parse_addresses(e).is_err()) { return Err("error_contact_email"); }
        if !self.birthday.trim().is_empty() && self.birthday != was.birthday && birthday::read(&self.birthday).is_none() { return Err("error_contact_birthday"); }
        Ok(())
    }
}

/// All that the tab of the contacts shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contacts { pub server: CardServer, pub books: Vec<Book>, pub all: Vec<Contact> }

impl Contacts {
    /// The books a new contact can go to.
    pub fn writable(&self) -> Vec<&Book> { self.books.iter().filter(|b| b.writable).collect() }

    /// The same with how many contacts each has, the fullest first: an import goes there.
    pub fn to_import(&self) -> Vec<(&Book, usize)> {
        let mut books: Vec<_> = self.writable().into_iter().map(|b| (b, self.all.iter().filter(|c| c.id.book == b.url).count())).collect();
        books.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        books
    }
}

/// What a file to import holds: its contacts, and its rows without any.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportFile { pub path: String, pub count: usize, pub without: usize }

/// What an import did; `backup`: where the contacts of before are kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Imported { pub added: usize, pub removed: usize, pub backup: String }

/// The key of the text of a kind; none when it is a name of the user's.
pub fn kind_text(kind: &str) -> Option<&'static str> {
    match kind { "home" => Some("kind_home"), "work" => Some("kind_work"), "cell" => Some("kind_cell"), _ => None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Security, Server};

    fn l(value: &str) -> Labeled { Labeled { kind: String::new(), value: value.into() } }

    fn ann() -> Contact { Contact { name: "Ann Élan".into(), organization: "Vélos".into(), emails: vec![l("ann@x.org")], phones: vec![l("+33 6 12 34 56 78")], labels: vec!["Équipe".into()], ..Contact::default() } }

    #[test]
    fn a_birthday_checked() {
        let typed = |b: &str| Typed { first: "Ann".into(), birthday: b.into(), ..Typed::default() };
        assert_eq!((typed("1980-02-03").check(), typed("").check(), typed("3/2/80").check()), (Ok(()), Ok(()), Err("error_contact_birthday")));
        assert_eq!(typed("circa 1800").check_from(&typed("circa 1800")), Ok(()));
    }

    #[test]
    fn the_password_stays_in_its_domain() {
        for (known, url) in [("https://contacts.icloud.com", "https://p42-contacts.iCloud.com:443/x"), ("https://dav.org", "https://dav.org:8443/a@b"), ("https://a.co.uk", "https://dav.a.co.uk"), ("http://127.0.0.1:5232", "http://127.0.0.1:5232/x"), ("http://localhost", "http://localhost/x")] {
            assert!(same_site(known, url), "{url}");
        }
        for (known, url) in [("https://contacts.icloud.com", "https://evil.org/icloud.com"), ("https://icloud.com", "https://icloud.com@evil.org"), ("https://icloud.com", "https://evil.org\\.icloud.com"), ("https://icloud.com", "https://noticloud.com"),
            ("https://a.co.uk", "https://b.co.uk"), ("https://10.0.0.1", "https://9.0.0.1"), ("https://dav.org", "http://localhost"), ("https://a.com", "https://com"), ("https://a.com", "")] {
            assert!(!same_site(known, url), "{url}");
        }
    }

    #[test]
    fn shown_and_found() {
        let c = ann();
        assert_eq!((c.shown(), c.detail(), c.recipient("ann@x.org").as_str()), ("Ann Élan", "Vélos", "Ann Élan <ann@x.org>"));
        for (typed, found) in [("", true), ("elan ANN", true), ("velo", true), ("x.org", true), ("equipe ann", true), ("6123", true), ("06 12", false), ("33 6 12", true), ("bob", false), ("ann bob", false)] { assert_eq!(c.fits(typed), found, "{typed}"); }
        let only = Contact { emails: vec![l("b@x.org")], ..Contact::default() };
        assert_eq!((only.shown(), only.detail(), only.recipient("b@x.org").as_str()), ("b@x.org", "", "b@x.org"));
        let mut all = [ann(), only, Contact { name: "Éric".into(), ..Contact::default() }, Contact::default()];
        sort(&mut all);
        assert_eq!(all.each_ref().map(|c| c.shown()), ["", "Ann Élan", "b@x.org", "Éric"]);
    }

    #[test]
    fn the_fullest_book_first() {
        let book = |url: &str, writable| Book { url: url.into(), writable, ..Book::default() };
        let of = |book: &str| Contact { id: ContactId { book: book.into(), ..ContactId::default() }, ..Contact::default() };
        let all = Contacts { books: vec![book("a", true), book("b", false), book("c", true)], all: vec![of("b"), of("b"), of("c")], ..Contacts::default() };
        assert_eq!(all.to_import().iter().map(|(b, n)| (b.url.as_str(), *n)).collect::<Vec<_>>(), [("c", 1), ("a", 0)]);
    }

    #[test]
    fn typed_and_checked() {
        let t = Typed::of(&ann());
        assert_eq!((t.emails.as_str(), t.check()), ("ann@x.org", Ok(())));
        assert_eq!(Typed::default().check(), Err("error_contact_empty"));
        assert_eq!(Typed { emails: "a@x.org, b".into(), ..t }.check(), Err("error_contact_email"));
        assert_eq!(pieces("a, b;;c\n"), ["a", "b", "c"]);
    }

    #[test]
    fn servers() {
        let mut a = Account::guess("me@my.ch");
        assert!(!CardServer::is_sure(&a));
        assert_eq!(CardServer::of(&a).unwrap().url, "https://imap.my.ch");
        assert!([Account::guess("me@gmail.com"), Account::guess("me@free.fr"), Account::default()].iter().all(|a| CardServer::of(a).is_none()));
        a.imap = Server::new("mail.infomaniak.com", 993, Security::Tls);
        assert_eq!(CardServer::of(&a), Some(CardServer { url: "https://sync.infomaniak.com".into(), login: "me@my.ch".into(), account: "me@my.ch".into() }));
        assert_eq!(CardServer::of(&Account::guess("me@fastmail.com")).unwrap().url, "https://carddav.fastmail.com");
        assert_eq!(CardServer::proposed(&Account::guess("me@gmail.com")), CardServer { login: "me@gmail.com".into(), ..CardServer::default() });
        assert_eq!(CardServer::typed_in(&a, "dav.org", " "), CardServer { url: "https://dav.org".into(), login: "me@my.ch".into(), account: "me@my.ch".into() });
        assert!(!CardServer::typed_in(&a, " ", "me").is_set());
        let all = [Account { inbox_of: "b".into(), ..Account::guess("only@x.org") }, Account::guess("b@x.org"), a];
        let owner = |account: &str, login: &str| CardServer { account: account.into(), ..CardServer::typed("dav.org", login) }.owner(&all).map(|a| a.name.clone());
        assert_eq!([owner("me@my.ch", ""), owner("gone", "me@my.ch"), owner("", "AB1")].map(Option::unwrap), ["me@my.ch", "me@my.ch", "b@x.org"]);
        assert!(CardServer::default().owner(&all).is_none());
        for (url, safe) in [("https://x", true), ("http://localhost:80/a", true), ("http://127.0.0.1", true), ("http://x", false), ("http://localhost.evil.org", false), ("http://localhost:80@evil.org", false), ("ftp://x", false)] { assert_eq!(is_safe(url), safe, "{url}"); }
    }
}
