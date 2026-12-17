//! What the mouse holds, mails or a tag, and what dropping it does.

use crate::folders::{inside, parent};
use crate::list::dropped;
use crate::mail::{Envelope, Folder, MailId};
use crate::wire::Action;

#[derive(Debug, Clone, PartialEq)]
pub enum Holding { Mails(Vec<Envelope>), Tag(Folder) }

#[derive(Debug, Clone, PartialEq)]
pub enum Dropped {
    Mails(Vec<MailId>, Action),
    /// The tag goes in the folder of this name, or in none.
    Tag(Folder, Option<String>),
}

impl Holding {
    /// What dropping it does on the folder `name` of the account, or on the account
    /// itself when empty; none when it can't go there.
    pub fn on(&self, folders: &[Folder], account: &str, name: &str) -> Option<Dropped> {
        let to = folders.iter().find(|f| f.account == account && f.name == name);
        match self {
            Self::Mails(mails) => dropped(folders, to?, mails).map(|(ids, action)| Dropped::Mails(ids, action)),
            Self::Tag(f) => goes_in(folders, f, account, name).then(|| Dropped::Tag(f.clone(), to.map(|t| t.name.clone()))),
        }
    }
}

/// Whether the tag `f` can go in the folder `name` of `account`, or in none when empty: not
/// where it is, not in itself.
pub fn goes_in(folders: &[Folder], f: &Folder, account: &str, name: &str) -> bool {
    if f.tag().is_none() || f.account != account { return false; }
    let now = parent(folders, f).map(|p| p.name.as_str());
    if name.is_empty() { return now.is_some(); }
    let tag = folders.iter().any(|t| t.account == account && t.name == name && t.tag().is_some());
    tag && now != Some(name) && name != f.name && inside(&f.name, name, f.sign).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::FolderKind;
    use crate::testing::envelope;

    #[test]
    fn a_tag_goes_in_another() {
        let folder = |account: &str, name: &str| Folder { account: account.into(), name: name.into(), label: name.into(), kind: FolderKind::guess(name, &[]), unread: 0, sign: None };
        let all = [folder("a", "INBOX"), folder("a", "Bills"), folder("a", "Clients"), folder("a", "Clients/Ann"), folder("b", "Bills")];
        let on = |i: usize, account: &str, name: &str| Holding::Tag(all[i].clone()).on(&all, account, name);
        assert_eq!(on(1, "a", "Clients"), Some(Dropped::Tag(all[1].clone(), Some("Clients".into()))));
        assert_eq!(on(3, "a", ""), Some(Dropped::Tag(all[3].clone(), None)));
        // Itself, what it holds, where it is, another account, the inbox, one that is not there
        for (i, account, name) in [(2, "a", "Clients"), (2, "a", "Clients/Ann"), (3, "a", "Clients"), (1, "a", ""), (1, "b", ""), (1, "b", "Bills"), (1, "a", "INBOX"), (0, "a", "Bills"), (1, "a", "Gone")] {
            assert_eq!(on(i, account, name), None, "{i} {account} {name}");
        }
        let mut e = envelope(1);
        e.id.account = "a".into();
        let mails = Holding::Mails(vec![e.clone()]);
        assert_eq!(mails.on(&all, "a", "Bills"), Some(Dropped::Mails(vec![e.id], Action::Move("Bills".into()))));
        assert_eq!(mails.on(&all, "a", ""), None);
    }
}
