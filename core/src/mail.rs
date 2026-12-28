//! What a mail is, for the list and the reader: its addresses, its folder, its
//! state, its parts.

use serde::{Deserialize, Serialize};

/// `Ann Lee <ann@example.org>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Address {
    #[serde(default)]
    pub name: String,
    pub email: String,
}

impl Address {
    pub fn new(name: &str, email: &str) -> Self { Self { name: name.trim().into(), email: email.trim().into() } }

    /// The name, else the address.
    pub fn shown(&self) -> &str { if self.name.is_empty() { &self.email } else { &self.name } }

    /// Whether both are the same mailbox (case does not count).
    pub fn same(&self, email: &str) -> bool { self.email.eq_ignore_ascii_case(email.trim()) }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if self.name.is_empty() { return f.write_str(&self.email); }
        // Characters with a meaning in an address list: the name in quotes
        if self.name.contains(|c: char| "()<>[]:;@\\,.\"".contains(c)) {
            return write!(f, "\"{}\" <{}>", self.name.replace('\\', "\\\\").replace('"', "\\\""), self.email);
        }
        write!(f, "{} <{}>", self.name, self.email)
    }
}

/// The addresses of a field as typed: `Ann <ann@a.org>, "Lee, Bob" <bob@b.org>; c@c.org`.
/// The first piece that is not an address, as the error.
pub fn parse_addresses(field: &str) -> Result<Vec<Address>, String> {
    let mut pieces = vec![String::new()];
    let (mut quoted, mut escaped) = (false, false);
    for c in field.chars() {
        match c {
            '"' if !escaped => quoted = !quoted,
            ',' | ';' | '\n' if !quoted => { pieces.push(String::new()); continue; }
            _ => {}
        }
        escaped = c == '\\' && !escaped;
        if let Some(p) = pieces.last_mut() { p.push(c); }
    }
    pieces.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).map(parse_address).collect()
}

fn parse_address(piece: &str) -> Result<Address, String> {
    let (name, email) = match piece.strip_suffix('>').and_then(|p| p.rsplit_once('<')) {
        Some((name, email)) => (name.trim(), email.trim()),
        None => ("", piece),
    };
    let name = match name.strip_prefix('"').and_then(|n| n.strip_suffix('"')) {
        Some(inner) => inner.replace("\\\"", "\"").replace("\\\\", "\\"),
        None => name.to_string(),
    };
    let valid = email.split_once('@').is_some_and(|(user, domain)| !user.is_empty() && !domain.is_empty() && !domain.contains('@'))
        && !email.contains(|c: char| c.is_whitespace() || c.is_control() || "<>\",;".contains(c));
    if valid { Ok(Address::new(&name, email)) } else { Err(piece.to_string()) }
}

/// A list of addresses, as a field shows it.
pub fn join_addresses(list: &[Address]) -> String {
    list.iter().map(Address::to_string).collect::<Vec<_>>().join(", ")
}

/// What a folder is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderKind { Inbox, Drafts, Sent, Archive, Junk, Trash, #[default] Other }

impl FolderKind {
    /// From the attributes the server gives (RFC 6154: `\Sent`, `\Trash`…), else the name.
    pub fn guess(name: &str, attributes: &[String]) -> Self {
        for a in attributes {
            match a.trim_start_matches('\\').to_ascii_lowercase().as_str() {
                "sent" => return Self::Sent,
                "drafts" => return Self::Drafts,
                "trash" => return Self::Trash,
                "junk" => return Self::Junk,
                "archive" | "all" => return Self::Archive,
                _ => {}
            }
        }
        let last = name.rsplit(['/', '.']).next().unwrap_or(name);
        match crate::names::fold(last).as_str() {
            _ if name.eq_ignore_ascii_case("inbox") => Self::Inbox,
            "sent" | "sent items" | "sent messages" | "envoyes" | "messages envoyes" | "elements envoyes" => Self::Sent,
            "drafts" | "draft" | "brouillons" => Self::Drafts,
            "trash" | "deleted items" | "deleted messages" | "corbeille" => Self::Trash,
            "junk" | "spam" | "junk e-mail" | "indesirables" | "courrier indesirable" => Self::Junk,
            "archive" | "archives" => Self::Archive,
            _ => Self::Other,
        }
    }

    /// The text that names it, whatever its server calls it.
    pub fn text(self) -> Option<&'static str> {
        Some(match self { Self::Inbox => "inbox", Self::Drafts => "drafts", Self::Sent => "folder_sent", Self::Archive => "folder_archive", Self::Junk => "folder_junk", Self::Trash => "folder_trash", Self::Other => return None })
    }
}

/// A folder of an account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub account: String,
    /// Its name on the server, as it writes it.
    pub name: String,
    /// The name shown.
    pub label: String,
    pub kind: FolderKind,
    pub unread: u32,
    /// What its server puts between a folder and those it holds; none when it is not known yet.
    #[serde(default)]
    pub sign: Option<char>,
}

impl Folder {
    /// The tag this folder is: a mail has the tags of the folders it is also in. None
    /// for those with a purpose of their own.
    pub fn tag(&self) -> Option<&str> { tag(self.kind, &self.label) }
}

/// The tag a folder of this kind and name is.
pub fn tag(kind: FolderKind, label: &str) -> Option<&str> {
    let own = kind == FolderKind::Other && !["[gmail]", "[google mail]"].iter().any(|g| label.to_lowercase().starts_with(g));
    own.then(|| short(label))
}

/// The name of a folder without the inbox some servers put all the others in, at times twice.
pub fn short(label: &str) -> &str {
    match label.get(..6) { Some(start) if label.len() > 6 && ["INBOX.", "INBOX/"].iter().any(|i| start.eq_ignore_ascii_case(i)) => short(&label[6..]), _ => label }
}

/// Where a mail is: its account, its folder, its number in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MailId {
    pub account: String,
    pub folder: String,
    pub uid: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flags {
    pub seen: bool,
    pub starred: bool,
    pub answered: bool,
}

/// A mail in a list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: MailId,
    /// `Message-ID`, without its brackets.
    pub message_id: String,
    /// The messages it answers, the oldest first (`References`, `In-Reply-To`).
    pub references: Vec<String>,
    pub from: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    /// `Reply-To`, when the answers go elsewhere.
    pub reply_to: Vec<Address>,
    pub subject: String,
    /// Seconds since 1970.
    pub date: i64,
    pub flags: Flags,
    pub has_attachments: bool,
    /// How its text begins, see `extract`.
    #[serde(default)]
    pub extract: String,
    /// The other folders it is in, see `Folder::tag`.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// The first words of a text, for the list: without what it quotes nor its links.
pub fn extract(text: &str) -> String {
    let words = text.lines().filter(|l| !l.trim_start().starts_with('>')).flat_map(str::split_whitespace).filter(|w| !w.contains("://"));
    let mut out = String::new();
    for w in words {
        if out.len() > 200 { break; }
        // Newsletters fill their beginning with characters of no width
        let seen: String = w.chars().filter(|c| !c.is_control() && !matches!(c, '\u{ad}' | '\u{34f}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}')).collect();
        if seen.is_empty() { continue; }
        if !out.is_empty() { out.push(' '); }
        out.push_str(&seen);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attachment {
    /// Its place among the attachments of the mail.
    pub index: usize,
    pub name: String,
    pub mime: String,
    pub size: usize,
}

/// A mail read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mail {
    pub envelope: Envelope,
    /// Its text, as it is or made from its HTML.
    pub text: String,
    /// Its HTML, cleaned: safe to show.
    pub html: Option<String>,
    /// Remote images were left out of `html`.
    pub blocked_images: bool,
    /// The server that received it says that its sender may be a false one.
    #[serde(default)]
    pub doubtful: bool,
    pub attachments: Vec<Attachment>,
}

/// `1536` → `1.5 kB`.
pub fn size_shown(bytes: usize) -> String {
    match bytes {
        0..1000 => format!("{bytes} B"),
        1000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

/// A name an attachment can be saved under: no folder, no control character, not hidden.
pub fn safe_file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).take(120).collect();
    let clean = clean.trim().trim_start_matches('.').trim_end_matches(['.', ' ']);
    if clean.is_empty() { "attachment".into() } else { clean.into() }
}

/// The site a link of a mail leads to, as it is told once followed: `www.a.org`
/// for `https://user@www.a.org:8080/page?x`.
pub fn site(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    host.split_once(':').map_or(host, |(h, _)| h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_read_and_written() {
        let list = parse_addresses("Ann <ann@a.org>, \"Lee, \\\"Bob\\\"\" <bob@b.org>; c@c.org,").unwrap();
        assert_eq!(list, [Address::new("Ann", "ann@a.org"), Address::new("Lee, \"Bob\"", "bob@b.org"), Address::new("", "c@c.org")]);
        assert_eq!(parse_addresses(&join_addresses(&list)).unwrap(), list);
        assert_eq!((list[0].shown(), list[2].shown()), ("Ann", "c@c.org"));
        assert!(list[0].same(" ANN@a.org"));
        for bad in ["ann", "a@", "@b", "a b@c.org", "Ann <a@b@c>"] { assert_eq!(parse_addresses(bad), Err(bad.to_string())); }
        assert_eq!(parse_addresses(" "), Ok(vec![]));
    }

    #[test]
    fn folders_guessed() {
        let guess = |name: &str| FolderKind::guess(name, &[]);
        assert_eq!(guess("inbox"), FolderKind::Inbox);
        assert_eq!(guess("INBOX.Envoyés"), FolderKind::Sent);
        assert_eq!(guess("Spam"), FolderKind::Junk);
        assert_eq!(guess("Drafts"), FolderKind::Drafts);
        assert_eq!(guess("Corbeille"), FolderKind::Trash);
        assert_eq!(guess("Archives"), FolderKind::Archive);
        assert_eq!(guess("Work"), FolderKind::Other);
        for (a, kind) in [("\\Sent", FolderKind::Sent), ("\\Drafts", FolderKind::Drafts), ("\\Trash", FolderKind::Trash), ("\\Junk", FolderKind::Junk), ("\\All", FolderKind::Archive)] {
            assert_eq!(FolderKind::guess("X", &["\\HasNoChildren".into(), a.into()]), kind);
        }
    }

    #[test]
    fn folders_that_are_tags() {
        let tag = |label: &str| Folder { account: "a".into(), name: label.into(), label: label.into(), kind: FolderKind::guess(label, &[]), unread: 0, sign: None }.tag().map(String::from);
        assert_eq!((tag("Work"), tag("INBOX.Work"), tag("Inbox/É/b")), (Some("Work".into()), Some("Work".into()), Some("É/b".into())));
        for none in ["INBOX", "Trash", "[Gmail]/Important"] { assert_eq!(tag(none), None, "{none}"); }
        assert_eq!((short("INBOX.INBOX.Work"), short("INBOX.INBOX")), ("Work", "INBOX"));
        assert_eq!((short("INBOX."), short("éééé")), ("INBOX.", "éééé"));
    }

    #[test]
    fn file_names_stay_in_their_folder() {
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("C:\\x\\a?.pdf"), "a_.pdf");
        assert_eq!(safe_file_name(".bashrc"), "bashrc");
        assert_eq!(safe_file_name(".."), "attachment");
        assert_eq!(safe_file_name("Été.pdf"), "Été.pdf");
    }

    #[test]
    fn extracts() {
        assert_eq!(extract("Hi  Ann,\n\n> quoted\nsee https://x.org/a now\u{200b} \u{200c}\u{34f}\n"), "Hi Ann, see now");
        assert!(extract(&"word ".repeat(1000)).len() < 220);
    }

    #[test]
    fn sizes() {
        assert_eq!([size_shown(12), size_shown(1536), size_shown(2_500_000)], ["12 B", "1.5 kB", "2.5 MB"]);
    }

    #[test]
    fn the_site_of_a_link() {
        assert_eq!(site("https://user@www.a.org:8080/page?x#y"), "www.a.org");
        assert_eq!(site("http://b.fr"), "b.fr");
        assert_eq!(site("https://c.org?q=1"), "c.org");
        assert_eq!(site("d.org/x"), "d.org");
        assert_eq!(site("https://e.org\\@bank.fr"), "e.org");
    }
}
