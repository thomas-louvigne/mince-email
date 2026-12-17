//! Folders inside others: an IMAP server tells it by the names, `Clients/Dupont`
//! or `Clients.Dupont`.

use crate::mail::{Folder, FolderKind};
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

/// What is left of `name` past the folder `of`.
fn inside<'a>(of: &str, name: &'a str) -> Option<&'a str> { name.strip_prefix(of)?.strip_prefix(['/', '.']).filter(|n| !n.is_empty()) }

/// The folder `f` is in. Not the inbox: some servers put all the others in it.
pub fn parent<'a>(folders: &'a [Folder], f: &Folder) -> Option<&'a Folder> {
    folders.iter().filter(|p| p.account == f.account && p.kind != FolderKind::Inbox && inside(&p.name, &f.name).is_some()).max_by_key(|p| p.name.len())
}

/// The name of `f` in the folder it is in.
pub fn own_name<'a>(folders: &[Folder], f: &'a Folder) -> &'a str { parent(folders, f).and_then(|p| inside(&p.label, &f.label)).unwrap_or(&f.label) }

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

    fn folder(name: &str) -> Folder { Folder { account: "a".into(), name: name.into(), label: name.into(), kind: FolderKind::guess(name, &[]), unread: 0 } }

    #[test]
    fn each_under_its_own() {
        let all: Vec<Folder> = ["INBOX", "INBOX.Old", "Clients", "Clients 2", "Clients.Été.Août", "Clients/Dupont", "Clients.Été", "Lost/Child"].map(folder).into();
        let shown: Vec<(usize, String)> = nested(&all).into_iter().map(|n| (n.depth, n.name)).collect();
        assert_eq!(shown.iter().map(|(d, n)| (*d, n.as_str())).collect::<Vec<_>>(),
            [(0, "INBOX"), (0, "INBOX.Old"), (0, "Clients"), (1, "Dupont"), (1, "Été"), (2, "Août"), (0, "Clients 2"), (0, "Lost/Child")]);
        let other = Folder { account: "b".into(), ..folder("Clients.Z") };
        assert_eq!(parent(&all, &other), None);
        assert_eq!(parents(&all, &["a"]), ["Clients", "Clients 2", "Clients.Été", "Clients.Été.Août", "Clients/Dupont", "Lost/Child", "Old"]);
        assert!(parents(&all, &["b"]).is_empty());
    }
}
