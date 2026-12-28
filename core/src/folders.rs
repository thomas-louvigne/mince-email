//! Folders inside others: an IMAP server tells it by the names, `Clients/Dupont`
//! or `Clients.Dupont`.

use crate::mail::{short, Folder, FolderKind};
use crate::names::fold;

/// A folder at its place under the others.
#[derive(Debug, Clone, PartialEq)]
pub struct Nested {
    pub folder: Folder,
    /// How many folders it is in.
    pub depth: usize,
    /// Its name without those of the folders it is in.
    pub name: String,
}

/// What is left of `name` past the folder `of`, on a server with this `sign` between them (see `Folder::sign`).
pub(crate) fn inside<'a>(of: &str, name: &'a str, sign: Option<char>) -> Option<&'a str> {
    name.strip_prefix(of)?.strip_prefix(|c| sign.map_or(c == '/' || c == '.', |s| c == s)).filter(|n| !n.is_empty())
}

/// What `name` is once the folder `was` is `to`: that folder or one inside it, else none.
pub fn renamed(name: &str, was: &str, to: &str, sign: Option<char>) -> Option<String> {
    (name == was || inside(was, name, sign).is_some()).then(|| format!("{to}{}", &name[was.len()..]))
}

/// The folder `f` is in. Not the inbox: some servers put all the others in it.
pub fn parent<'a>(folders: &'a [Folder], f: &Folder) -> Option<&'a Folder> {
    folders.iter().filter(|p| p.account == f.account && p.kind != FolderKind::Inbox && inside(&p.name, &f.name, f.sign).is_some()).max_by_key(|p| p.name.len())
}

/// The name of `f` in the folder it is in.
pub fn own_name<'a>(folders: &[Folder], f: &'a Folder) -> &'a str { parent(folders, f).and_then(|p| inside(&p.label, &f.label, f.sign)).unwrap_or(&f.label) }

/// What the folder `f` is called on the screen, `name` being its own: those with a purpose by
/// it, in the language of the user. Not when two have the same, nor inside another.
pub fn title(folders: &[Folder], f: &Folder, name: &str, text: impl Fn(&str) -> String) -> String {
    let alone = parent(folders, f).is_none() && folders.iter().filter(|o| o.account == f.account && o.kind == f.kind).count() < 2;
    f.kind.text().filter(|_| alone).map_or_else(|| short(name).to_string(), text)
}

/// The folders, each followed by those it holds.
pub fn nested(folders: &[Folder]) -> Vec<Nested> {
    fn add(folders: &[Folder], of: Option<&Folder>, depth: usize, out: &mut Vec<Nested>) {
        for f in folders.iter().filter(|f| parent(folders, f) == of) {
            out.push(Nested { folder: f.clone(), depth, name: own_name(folders, f).to_string() });
            add(folders, Some(f), depth + 1, out);
        }
    }
    let mut out = Vec::with_capacity(folders.len());
    add(folders, None, 0, &mut out);
    out
}

/// The tags of these accounts a new folder or tag can go in.
pub fn parents(folders: &[Folder], accounts: &[&str]) -> Vec<String> {
    let mut names: Vec<&str> = folders.iter().filter(|f| accounts.contains(&f.account.as_str())).filter_map(Folder::tag).collect();
    names.sort_by_key(|n| fold(n));
    names.dedup();
    names.into_iter().map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> Folder { Folder { account: "a".into(), name: name.into(), label: name.into(), kind: FolderKind::guess(name, &[]), unread: 0, sign: None } }

    #[test]
    fn those_inside_follow() {
        assert_eq!(["A", "A.B", "AB", "Z"].map(|n| renamed(n, "A", "X.A", None)), [Some("X.A".into()), Some("X.A.B".into()), None, None]);
    }

    #[test]
    fn titles_by_purpose() {
        let titles = |names: &[&str]| { let all: Vec<Folder> = names.iter().map(|n| folder(n)).collect(); all.iter().map(|f| title(&all, f, &f.label, |k| format!("<{k}>"))).collect::<Vec<_>>() };
        assert_eq!(titles(&["INBOX", "INBOX.INBOX.Sent", "INBOX.INBOX.Junk", "INBOX.test"]), ["<inbox>", "<folder_sent>", "<folder_junk>", "test"]);
        assert_eq!(titles(&["Sent", "INBOX.Sent Items", "Clients", "Clients.Archives"]), ["Sent", "Sent Items", "Clients", "Clients.Archives"]);
    }

    #[test]
    fn each_under_its_own() {
        let all: Vec<Folder> = ["INBOX", "INBOX.Old", "Clients", "Clients 2", "Clients.Été.Août", "Clients/Dupont", "Clients.Été", "Lost/Child"].map(folder).into();
        let shown: Vec<(usize, String)> = nested(&all).into_iter().map(|n| (n.depth, n.name)).collect();
        assert_eq!(shown.iter().map(|(d, n)| (*d, n.as_str())).collect::<Vec<_>>(),
            [(0, "INBOX"), (0, "INBOX.Old"), (0, "Clients"), (1, "Dupont"), (1, "Été"), (2, "Août"), (0, "Clients 2"), (0, "Lost/Child")]);
        // Once the sign of the server is known, the other is only a letter
        let slash: Vec<Folder> = ["v1", "v1.2", "v1/b"].map(|n| Folder { sign: Some('/'), ..folder(n) }).into();
        assert_eq!(nested(&slash).into_iter().map(|n| (n.depth, n.name)).collect::<Vec<_>>(), [(0, "v1".into()), (1, "b".into()), (0, "v1.2".to_string())]);
        assert_eq!((renamed("v1.2", "v1", "x", Some('/')), renamed("v1/b", "v1", "x", Some('/'))), (None, Some("x/b".into())));
        let other = Folder { account: "b".into(), ..folder("Clients.Z") };
        assert_eq!(parent(&all, &other), None);
        assert_eq!(parents(&all, &["a"]), ["Clients", "Clients 2", "Clients.Été", "Clients.Été.Août", "Clients/Dupont", "Lost/Child", "Old"]);
        assert!(parents(&all, &["b"]).is_empty());
    }
}
