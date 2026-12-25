//! The lines of the list of the mails: a conversation is one line, unfolded on demand.

use crate::keybindings::MailAction;
use crate::account::Account;
use crate::mail::{Envelope, Folder, FolderKind, MailId};
use crate::threads::{flat, group};
use crate::wire::{Action, Source};
use std::collections::HashSet;
use std::ops::RangeInclusive;

/// A line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The place of its mail in the list given.
    pub mail: usize,
    /// How many mails the conversation holds; 0 for a mail inside an unfolded one.
    pub count: usize,
    /// The mail, or one of the folded conversation, is not read.
    pub unread: bool,
    pub starred: bool,
}

/// What names a conversation while the list changes: its oldest mail there.
pub fn key(e: &Envelope) -> String { format!("{}/{}/{}", e.id.account, e.id.folder, e.id.uid) }

/// The lines of `mails`, by conversation or not; `unfolded`: the conversations open.
pub fn rows(mails: &[Envelope], conversations: bool, unfolded: &HashSet<String>) -> Vec<Row> {
    let threads = if conversations { group(mails) } else { flat(mails) };
    let mut rows = vec![];
    for t in threads {
        let open = t.0.len() > 1 && unfolded.contains(&key(&mails[t.0[0]]));
        let any = |f: fn(&Envelope) -> bool| if open { f(&mails[t.last()]) } else { t.0.iter().any(|&i| f(&mails[i])) };
        rows.push(Row { mail: t.last(), count: t.0.len(), unread: any(|e| !e.flags.seen), starred: any(|e| e.flags.starred) });
        if open {
            rows.extend(t.0.iter().rev().skip(1).map(|&i| Row { mail: i, count: 0, unread: !mails[i].flags.seen, starred: mails[i].flags.starred }));
        }
    }
    rows
}

/// The key of the conversation of the line `row`.
pub fn key_of(mails: &[Envelope], row: usize, rows: &[Row]) -> Option<String> {
    let head = (0..=row).rev().find(|&i| rows.get(i).is_some_and(|r| r.count > 0))?;
    let thread = group(mails).into_iter().find(|t| t.0.contains(&rows[head].mail))?;
    (thread.0.len() > 1).then(|| key(&mails[thread.0[0]]))
}

/// The places of the mails `lines` stand for: a folded conversation, all of its own.
pub fn behind(mails: &[Envelope], rows: &[Row], lines: RangeInclusive<usize>) -> Vec<usize> {
    let threads = std::cell::LazyCell::new(|| group(mails));
    lines.filter_map(|i| Some((i, rows.get(i)?))).flat_map(|(i, r)| {
        let folded = r.count > 1 && rows.get(i + 1).is_none_or(|next| next.count > 0);
        let thread = if folded { threads.iter().find(|t| t.0.contains(&r.mail)) } else { None };
        thread.map_or_else(|| vec![r.mail], |t| t.0.clone())
    }).collect()
}

/// `mails` as `action` will leave them, shown before the server has done it.
pub fn apply(mails: &mut Vec<Envelope>, ids: &HashSet<MailId>, action: &Action) {
    if action.takes_away() { return mails.retain(|e| !ids.contains(&e.id)); }
    for e in mails.iter_mut().filter(|e| ids.contains(&e.id)) {
        match action {
            Action::Seen(on) => e.flags.seen = *on,
            Action::Star(on) => e.flags.starred = *on,
            Action::Tag(name, on) => { e.tags.retain(|t| t != name); if *on { e.tags.push(name.clone()); } }
            _ => {}
        }
    }
}

/// The tags of the accounts of `mails`, each with whether all of them have it.
pub fn tag_choices(folders: &[Folder], mails: &[Envelope]) -> Vec<(String, bool)> {
    let of_mails = folders.iter().filter(|f| mails.iter().any(|e| e.id.account == f.account));
    let mut names: Vec<&str> = of_mails.filter_map(Folder::tag).collect();
    names.sort_by_key(|n| crate::names::fold(n));
    names.dedup();
    names.into_iter().map(|n| (n.to_string(), mails.iter().all(|e| e.tags.iter().any(|t| t == n)))).collect()
}

/// Whether `source` is a folder of spam.
pub fn is_junk(folders: &[Folder], source: &Source) -> bool { is_a(FolderKind::Junk, folders, source) }

/// Whether `source` is the trash of an account.
pub fn is_trash(folders: &[Folder], source: &Source) -> bool { is_a(FolderKind::Trash, folders, source) }

fn is_a(kind: FolderKind, folders: &[Folder], source: &Source) -> bool {
    matches!(source, Source::Folder { account, name } if folders.iter().any(|f| f.kind == kind && f.account == *account && f.name == *name))
}

/// What deletes all that the folder `source` holds, when it is the spam or the trash.
pub fn emptied_by(folders: &[Folder], source: &Source) -> Option<MailAction> {
    if is_junk(folders, source) { Some(MailAction::DeleteAllSpam) } else { is_trash(folders, source).then_some(MailAction::EmptyTrash) }
}

/// Whether all these mails are in the spam.
pub fn in_junk(folders: &[Folder], mails: &[Envelope]) -> bool {
    !mails.is_empty() && mails.iter().all(|e| folders.iter().any(|f| f.kind == FolderKind::Junk && f.account == e.id.account && f.name == e.id.folder))
}

/// Whether one of these mails is in the trash: deleted, it is gone for good.
pub fn in_trash(folders: &[Folder], ids: &[MailId]) -> bool {
    folders.iter().any(|f| f.kind == FolderKind::Trash && ids.iter().any(|id| f.account == id.account && f.name == id.folder))
}

/// Whether these mails can go to one folder: they are of one account.
pub fn of_one_account(ids: &[MailId]) -> bool { ids.windows(2).all(|w| w[0].account == w[1].account) }

/// The account in use: that of the folder shown, else of the mail of the cursor, else the first one.
pub fn account_in_use<'a>(source: &'a crate::wire::Source, selected: Option<&'a Envelope>, mailboxes: &'a [Account]) -> &'a str {
    match (source, selected) {
        (crate::wire::Source::Folder { account, .. }, _) => account,
        (_, Some(e)) => &e.id.account,
        _ => mailboxes.first().map_or("", |a| &a.name),
    }
}

/// What dropping `mails` on the folder `to` does, and to which of them; none when they
/// are all there, or when one is of another account.
pub fn dropped(folders: &[Folder], to: &Folder, mails: &[Envelope]) -> Option<(Vec<MailId>, Action)> {
    if mails.iter().any(|e| e.id.account != to.account) { return None; }
    let ids: Vec<MailId> = mails.iter().filter(|e| e.id.folder != to.name).map(|e| e.id.clone()).collect();
    let action = match to.kind {
        FolderKind::Trash => Action::Delete,
        FolderKind::Archive => Action::Archive,
        FolderKind::Inbox if in_junk(folders, mails) => Action::NotSpam,
        _ => Action::Move(to.name.clone()),
    };
    (!ids.is_empty()).then_some((ids, action))
}

/// Where the cursor at `at` goes when the mails `gone` leave: to the next one, else the one before.
pub fn after(mails: &[Envelope], rows: &[Row], at: usize, gone: &HashSet<MailId>) -> Option<MailId> {
    let there = |r: &&Row| !gone.contains(&mails[r.mail].id);
    let at = at.min(rows.len());
    rows[at..].iter().find(there).or_else(|| rows[..at].iter().rev().find(there)).map(|r| mails[r.mail].id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::envelope;

    #[test]
    fn conversations_fold() {
        let mut mails: Vec<Envelope> = (1..=3).map(|n| Envelope { date: n.into(), ..envelope(n) }).collect();
        mails[2].references = vec![mails[0].message_id.clone()];
        mails[2].flags.seen = true;
        mails[0].flags.starred = true;
        let mut open = HashSet::new();
        let folded = rows(&mails, true, &open);
        assert_eq!(folded, [Row { mail: 2, count: 2, unread: true, starred: true }, Row { mail: 1, count: 1, unread: true, starred: false }]);
        assert_eq!(key_of(&mails, 1, &folded), None);
        open.insert(key_of(&mails, 0, &folded).unwrap());
        let unfolded = rows(&mails, true, &open);
        assert_eq!(unfolded.iter().map(|r| (r.mail, r.count, r.unread)).collect::<Vec<_>>(), [(2, 2, false), (0, 0, true), (1, 1, true)]);
        assert_eq!(key_of(&mails, 1, &unfolded), key_of(&mails, 0, &unfolded));
        assert_eq!(rows(&mails, false, &open).iter().map(|r| r.mail).collect::<Vec<_>>(), [2, 1, 0]);
        assert_eq!(key_of(&[], 0, &[]), None);
        // Folded, a line stands for its conversation
        assert_eq!((behind(&mails, &folded, 0..=0), behind(&mails, &folded, 0..=9)), (vec![0, 2], vec![0, 2, 1]));
        assert_eq!(behind(&mails, &unfolded, 0..=0), [2]);
    }

    #[test]
    fn dropped_on_a_folder() {
        let folder = |account: &str, name: &str| Folder { account: account.into(), name: name.into(), label: name.into(), kind: FolderKind::guess(name, &[]), unread: 0, sign: None };
        let account = envelope(1).id.account;
        let folders = ["INBOX", "Trash", "Archive", "Spam", "Bills"].map(|n| folder(&account, n));
        let at = |uid: u32, name: &str| { let mut e = envelope(uid); e.id.folder = name.into(); e };
        let on = |i: usize, mails: &[Envelope]| dropped(&folders, &folders[i], mails).map(|(ids, a)| (ids.len(), a));
        let inbox = [at(1, "INBOX"), at(2, "INBOX")];
        assert_eq!((on(0, &inbox), on(1, &inbox), on(2, &inbox), on(4, &inbox)), (None, Some((2, Action::Delete)), Some((2, Action::Archive)), Some((2, Action::Move("Bills".into())))));
        // Those already there stay there
        assert_eq!(on(4, &[at(1, "INBOX"), at(2, "Bills")]), Some((1, Action::Move("Bills".into()))));
        assert_eq!((on(0, &[at(1, "Spam")]), on(0, &[at(1, "Bills")])), (Some((1, Action::NotSpam)), Some((1, Action::Move("INBOX".into())))));
        assert_eq!((dropped(&folders, &folder("other", "Bills"), &inbox), on(4, &[])), (None, None));
        assert!(in_trash(&folders, &[at(2, "INBOX").id, at(1, "Trash").id]) && !in_trash(&folders, &[at(1, "INBOX").id]));
        let by = |name: &str| emptied_by(&folders, &crate::wire::Source::Folder { account: account.clone(), name: name.into() });
        assert_eq!(["Spam", "Trash", "INBOX", "Gone"].map(by), [Some(MailAction::DeleteAllSpam), Some(MailAction::EmptyTrash), None, None]);
        assert_eq!(emptied_by(&folders, &crate::wire::Source::Inboxes), None);
        let elsewhere = MailId { account: "other".into(), ..envelope(3).id };
        assert!(of_one_account(&[]) && of_one_account(&[at(1, "INBOX").id, at(2, "Bills").id]) && !of_one_account(&[at(1, "INBOX").id, elsewhere]));
        let (source, mine) = (crate::wire::Source::Folder { account: "f".into(), name: "x".into() }, [Account { name: "first".into(), ..Account::default() }]);
        assert_eq!((account_in_use(&source, None, &mine), account_in_use(&crate::wire::Source::Inboxes, Some(&inbox[0]), &mine), account_in_use(&crate::wire::Source::Starred, None, &mine), account_in_use(&crate::wire::Source::Starred, None, &[])), ("f", account.as_str(), "first", ""));
        assert!(in_junk(&folders, &[at(1, "Spam")]) && !in_junk(&folders, &[at(1, "Spam"), at(2, "INBOX")]) && !in_junk(&folders, &[]));
    }

    #[test]
    fn shown_before_it_is_done() {
        let mut mails: Vec<Envelope> = (1..=3).map(|n| Envelope { date: 10 - i64::from(n), ..envelope(n) }).collect();
        let ids = |uids: &[u32]| uids.iter().map(|u| envelope(*u).id).collect::<HashSet<_>>();
        let lines = rows(&mails, false, &HashSet::new());
        let next = |at, gone: &[u32]| after(&mails, &lines, at, &ids(gone)).map(|i| i.uid);
        assert_eq!((next(0, &[1]), next(2, &[3]), next(0, &[1, 2]), next(1, &[1, 2, 3]), next(9, &[])), (Some(2), Some(2), Some(3), None, Some(3)));
        for a in [Action::Seen(true), Action::Star(true), Action::Tag("x".into(), true), Action::Tag("x".into(), true)] { apply(&mut mails, &ids(&[1]), &a); }
        assert!(mails[0].flags.seen && mails[0].flags.starred && mails[0].tags == ["x"] && mails[1].tags.is_empty());
        let folder = |account: &str, name: &str| Folder { account: account.into(), name: name.into(), label: name.into(), kind: crate::mail::FolderKind::guess(name, &[]), unread: 0, sign: None };
        let folders = [folder("work", "x"), folder("work", "Été"), folder("work", "Trash"), folder("home", "z")];
        assert_eq!(tag_choices(&folders, &mails[..1]), [("Été".to_string(), false), ("x".to_string(), true)]);
        assert_eq!(tag_choices(&folders, &mails)[1], ("x".to_string(), false));
        apply(&mut mails, &ids(&[1]), &Action::Tag("x".into(), false));
        apply(&mut mails, &ids(&[2]), &Action::Archive);
        assert!(mails.len() == 2 && mails[0].tags.is_empty());
    }
}
