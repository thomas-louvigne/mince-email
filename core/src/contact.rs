//! The contacts of the address books: what is shown of them, what is typed, the search.

use crate::account::Account;
use crate::mail::{parse_addresses, Address};
use crate::names::fold;
use serde::{Deserialize, Serialize};

/// The server of the address books (CardDAV), in `settings.yaml`. Its password is in the keyring.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardServer { pub url: String, pub login: String }

impl CardServer {
    pub fn is_set(&self) -> bool { !self.url.is_empty() }

    /// As typed: the scheme may be left out.
    pub fn typed(url: &str, login: &str) -> Self {
        let url = url.trim();
        Self { url: if url.is_empty() || url.contains("://") { url.into() } else { format!("https://{url}") }, login: login.trim().into() }
    }

    /// The server of the contacts that goes with the mail account `a`, with the login of its
    /// mails. Nothing known: the server of its mails itself, which has the password already.
    pub fn of(a: &Account) -> Option<Self> {
        if let Some(url) = provider(a) { return Some(Self::typed(url, a.login())); }
        (!a.imap.host.is_empty() && !a.is_known() && a.note().is_none()).then(|| Self::typed(&a.imap.host, a.login()))
    }

    /// Whether the provider of `a` is known to have contacts.
    pub fn is_sure(a: &Account) -> bool { provider(a).is_some() }

    /// The server to propose for the mail accounts, when it is known.
    pub fn guess(accounts: &[Account]) -> Self {
        let Some((a, url)) = accounts.iter().find_map(|a| Some((a, provider(a)?))) else { return Self::default() };
        // Infomaniak may want its own identifier, not the address
        Self::typed(url, if url.contains("infomaniak") { "" } else { a.login() })
    }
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

/// An address book of the server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book { pub url: String, pub name: String, pub writable: bool }

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContactId { pub book: String, pub href: String }

/// A number, an address, with what it is: `home`, `work`, `cell`, or a name of the user's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Labeled { pub kind: String, pub value: String }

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
        let all = [&self.name, &self.organization, &self.note].into_iter().chain(self.emails.iter().chain(&self.phones).chain(&self.addresses).map(|l| &l.value)).map(|t| fold(t)).collect::<Vec<_>>().join("\n");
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
    pub note: String,
}

/// The pieces of a field that holds several.
pub fn pieces(field: &str) -> Vec<String> { field.split([',', ';', '\n']).map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect() }

impl Typed {
    pub fn of(c: &Contact) -> Self {
        let join = |all: &[Labeled]| all.iter().map(|l| l.value.as_str()).collect::<Vec<_>>().join(", ");
        Self { first: c.first.clone(), last: c.last.clone(), organization: c.organization.clone(), emails: join(&c.emails), phones: join(&c.phones), note: c.note.clone() }
    }

    /// What is wrong with it, as the key of its text.
    pub fn check(&self) -> Result<(), &'static str> {
        if [&self.first, &self.last, &self.organization, &self.emails, &self.phones].iter().all(|f| f.trim().is_empty()) { return Err("error_contact_empty"); }
        if pieces(&self.emails).iter().any(|e| parse_addresses(e).is_err()) { return Err("error_contact_email"); }
        Ok(())
    }
}

/// All that the tab of the contacts shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contacts { pub server: CardServer, pub books: Vec<Book>, pub all: Vec<Contact> }

impl Contacts {
    /// The books a new contact can go to.
    pub fn writable(&self) -> Vec<&Book> { self.books.iter().filter(|b| b.writable).collect() }
}

/// The key of the text of a kind; none when it is a name of the user's.
pub fn kind_text(kind: &str) -> Option<&'static str> {
    match kind { "home" => Some("kind_home"), "work" => Some("kind_work"), "cell" => Some("kind_cell"), _ => None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Security, Server};

    fn l(value: &str) -> Labeled { Labeled { kind: String::new(), value: value.into() } }

    fn ann() -> Contact { Contact { name: "Ann Élan".into(), organization: "Vélos".into(), emails: vec![l("ann@x.org")], phones: vec![l("+33 6 12 34 56 78")], ..Contact::default() } }

    #[test]
    fn shown_and_found() {
        let c = ann();
        assert_eq!((c.shown(), c.detail(), c.recipient("ann@x.org").as_str()), ("Ann Élan", "Vélos", "Ann Élan <ann@x.org>"));
        for (typed, found) in [("", true), ("elan ANN", true), ("velo", true), ("x.org", true), ("6123", true), ("06 12", false), ("33 6 12", true), ("bob", false), ("ann bob", false)] { assert_eq!(c.fits(typed), found, "{typed}"); }
        let only = Contact { emails: vec![l("b@x.org")], ..Contact::default() };
        assert_eq!((only.shown(), only.detail(), only.recipient("b@x.org").as_str()), ("b@x.org", "", "b@x.org"));
        let mut all = [ann(), only, Contact { name: "Éric".into(), ..Contact::default() }, Contact::default()];
        sort(&mut all);
        assert_eq!(all.each_ref().map(|c| c.shown()), ["", "Ann Élan", "b@x.org", "Éric"]);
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
        assert!(!CardServer::guess(std::slice::from_ref(&a)).is_set() && !CardServer::is_sure(&a));
        assert_eq!(CardServer::of(&a).unwrap().url, "https://imap.my.ch");
        assert!([Account::guess("me@gmail.com"), Account::guess("me@free.fr"), Account::default()].iter().all(|a| CardServer::of(a).is_none()));
        a.imap = Server::new("mail.infomaniak.com", 993, Security::Tls);
        assert_eq!(CardServer::of(&a), Some(CardServer { url: "https://sync.infomaniak.com".into(), login: "me@my.ch".into() }));
        assert_eq!(CardServer::guess(&[a]), CardServer { url: "https://sync.infomaniak.com".into(), login: String::new() });
        assert_eq!(CardServer::guess(&[Account::guess("me@icloud.com")]).login, "me@icloud.com");
        assert_eq!(CardServer::guess(&[Account::guess("me@fastmail.com")]).url, "https://carddav.fastmail.com");
        for (url, safe) in [("https://x", true), ("http://localhost:80/a", true), ("http://127.0.0.1", true), ("http://x", false), ("http://localhost.evil.org", false), ("http://localhost:80@evil.org", false), ("ftp://x", false)] { assert_eq!(is_safe(url), safe, "{url}"); }
    }
}
