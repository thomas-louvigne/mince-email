//! What the list says besides its mails: a line read aloud, its tags, its title,
//! and what stands there when it is empty.

use crate::account::{mailboxes, Account, LINES};
use crate::i18n::Texts;
use crate::keybindings::MailAction;
use crate::list::{is_junk, Row};
use crate::mail::{Envelope, Folder, FolderKind, MailId};
use crate::phrases::{one, Phrases};
use crate::threads::group;
use crate::wire::Source;
use std::collections::HashSet;

/// Whether two accounts share a colour: their mails then need the name of theirs.
pub fn needs_names(accounts: &[Account]) -> bool { mailboxes(accounts).count() > LINES.len() }

/// The first tags of a mail, at most `room`, and how many are left out. `here`: the
/// tag whose folder is shown, not repeated on each mail.
pub fn tags_shown<'a>(tags: &'a [String], here: Option<&str>, room: usize) -> (Vec<&'a str>, usize) {
    let all: Vec<&str> = tags.iter().map(String::as_str).filter(|t| Some(*t) != here).collect();
    let left = all.len().saturating_sub(room);
    (all.into_iter().take(room).collect(), left)
}

/// A line as a screen reader says it: all that its station and its icons show.
/// `account`: named when the list mixes several.
pub fn spoken(texts: &Texts, row: &Row, e: &Envelope, account: Option<&str>, date: &str) -> String {
    let said = |on: bool, key: &str| on.then(|| texts.get(key).to_string());
    [
        said(row.unread, "line_unread"), account.map(String::from), Some(e.from.shown().to_string()), Some(e.subject.clone()), Some(date.to_string()),
        (row.count > 1).then(|| texts.with("mails_count", &[("count", &row.count.to_string())])),
        said(row.starred, "line_starred"), said(e.flags.answered, "line_answered"), said(e.has_attachments, "line_attachments"),
        (!e.tags.is_empty()).then(|| format!("{} {}", texts.get("tags"), e.tags.join(" "))),
    ].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
}

/// The text of a list without mails; `luck`: a number at random, that chooses among the phrases.
pub fn nothing(texts: &Texts, phrases: &Phrases, luck: usize, source: &Source, folders: &[Folder]) -> String {
    let inbox = |account: &str, name: &str| folders.iter().any(|f| f.kind == FolderKind::Inbox && f.account == account && f.name == name);
    match source {
        Source::Search(query) => texts.with("no_mail_found", &[("query", query)]),
        Source::Inboxes => one(&phrases.inbox, luck).unwrap_or(texts.get("no_mail_inbox")).into(),
        Source::Folder { account, name } if inbox(account, name) => one(&phrases.inbox, luck).unwrap_or(texts.get("no_mail_inbox")).into(),
        Source::Drafts => texts.get("no_draft").into(),
        s if is_junk(folders, s) => one(&phrases.spam, luck).unwrap_or(texts.get("no_mail")).into(),
        _ => texts.get("no_mail").into(),
    }
}

/// The name of a folder over its list, with its account when there are several.
pub fn titled(name: &str, account: &str, accounts: &[Account]) -> String {
    if mailboxes(accounts).count() > 1 { format!("{name} · {account}") } else { name.into() }
}

/// The key of the text that says `count` mails of a folder are marked `read`, or not.
pub fn marked(read: bool, count: usize) -> String {
    format!("marked_{}_{}", if read { "read" } else { "unread" }, match count { 0 => "none", 1 => "one", _ => "many" })
}

/// What the menu of `mails` offers: to mark them read, unread, or both when some are and others not.
pub fn menu(in_junk: bool, mails: &[Envelope]) -> Vec<MailAction> {
    let some = |seen: bool| mails.iter().any(|e| e.flags.seen == seen);
    [
        Some(MailAction::Reply), Some(MailAction::Archive), Some(MailAction::Move), Some(MailAction::Tag),
        some(false).then_some(MailAction::MarkRead), some(true).then_some(MailAction::MarkUnread),
        Some(if in_junk { MailAction::NotSpam } else { MailAction::Spam }), Some(MailAction::Delete),
    ].into_iter().flatten().collect()
}

/// The first line that stands for one of the mails `ids`, a folded conversation included.
pub fn row_of(mails: &[Envelope], rows: &[Row], ids: &[MailId]) -> Option<usize> {
    let ids: HashSet<&MailId> = ids.iter().collect();
    let line = |mail: usize| rows.iter().position(|r| r.mail == mail);
    let found: Vec<usize> = (0..mails.len()).filter(|&i| ids.contains(&mails[i].id)).collect();
    found.iter().filter_map(|&i| line(i)).min().or_else(|| {
        let first = found.first()?;
        group(mails).into_iter().find(|t| t.0.contains(first))?.0.into_iter().filter_map(line).min()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::rows;
    use crate::testing::envelope;

    fn accounts(n: usize) -> Vec<Account> { (0..n).map(|i| Account { name: format!("a{i}"), ..Account::default() }).collect() }

    #[test]
    fn tags_that_fit() {
        let tags: Vec<String> = ["a", "b", "c"].map(String::from).into();
        assert_eq!(tags_shown(&tags, None, 1), (vec!["a"], 2));
        assert_eq!(tags_shown(&tags, Some("a"), 2), (vec!["b", "c"], 0));
        assert_eq!(tags_shown(&[], None, 1), (vec![], 0));
    }

    #[test]
    fn a_line_said_aloud() {
        let texts = Texts::default();
        let mut e = Envelope { subject: "Lunch".into(), tags: vec!["Family".into()], has_attachments: true, ..envelope(1) };
        e.flags.answered = true;
        let who = e.from.shown().to_string();
        let row = Row { mail: 0, count: 3, unread: true, starred: true };
        assert_eq!(spoken(&texts, &row, &e, Some("work"), "Dec 17"), format!("Unread, work, {who}, Lunch, Dec 17, 3 mails, starred, answered, with attachments, Tags Family"));
        let plain = Envelope { subject: String::new(), ..envelope(1) };
        assert_eq!(spoken(&texts, &Row { count: 1, unread: false, starred: false, ..row }, &plain, None, "Dec 17"), format!("{who}, Dec 17"));
    }

    #[test]
    fn an_empty_list_says_why() {
        let texts = Texts::default();
        let folder = |name: &str| Folder { account: "a".into(), name: name.into(), label: name.into(), kind: FolderKind::guess(name, &[]), unread: 0, sign: None };
        let of = |name: &str| Source::Folder { account: "a".into(), name: name.into() };
        let phrases = Phrases::read(&texts, |_| None);
        let with = |phrases: &Phrases, luck: usize, s: &Source| nothing(&texts, phrases, luck, s, &[folder("INBOX"), folder("Bills"), folder("Spam")]);
        let said = |s: &Source| with(&phrases, 1, s);
        assert_eq!(said(&of("INBOX")), said(&Source::Inboxes));
        assert_eq!(said(&of("Bills")), said(&Source::Starred));
        assert!(said(&Source::Search("zz".into())).contains("zz"));
        assert_eq!([of("INBOX"), of("Bills"), of("Spam"), Source::Drafts].iter().map(said).collect::<HashSet<_>>().len(), 4);
        // Another phrase another time; none left by the user, a plain text
        assert_ne!(with(&phrases, 0, &of("Spam")), said(&of("Spam")));
        assert_eq!(with(&Phrases::default(), 1, &of("Spam")), said(&of("Bills")));
        assert_eq!(with(&Phrases::default(), 1, &of("INBOX")), texts.get("no_mail_inbox"));
    }

    #[test]
    fn accounts_named_when_needed() {
        assert_eq!((titled("Inbox", "a0", &accounts(1)), titled("Inbox", "a0", &accounts(2))), ("Inbox".into(), "Inbox · a0".into()));
        assert!(!needs_names(&accounts(6)) && needs_names(&accounts(7)));
    }

    #[test]
    fn the_menu_sorts() {
        for (read, n) in [(true, 0), (true, 1), (false, 2), (false, 0)] { let key = marked(read, n); assert_ne!(Texts::default().get(&key), key); }
        assert!(menu(false, &[]).contains(&MailAction::Archive) && menu(false, &[]).contains(&MailAction::Spam) && !menu(true, &[]).contains(&MailAction::Spam));
        let mut mails = [envelope(1), envelope(2)];
        let marks = |m: &[Envelope]| menu(false, m).into_iter().filter(|a| matches!(a, MailAction::MarkRead | MailAction::MarkUnread)).collect::<Vec<_>>();
        for e in &mut mails { e.flags.seen = true; }
        assert_eq!(marks(&mails), [MailAction::MarkUnread]);
        mails[0].flags.seen = false;
        assert_eq!((marks(&mails), marks(&mails[..1])), (vec![MailAction::MarkRead, MailAction::MarkUnread], vec![MailAction::MarkRead]));
    }

    #[test]
    fn a_mail_found_again() {
        let mut mails: Vec<Envelope> = (1..=3).map(|n| Envelope { date: n.into(), ..envelope(n) }).collect();
        mails[2].references = vec![mails[0].message_id.clone()];
        let folded = rows(&mails, true, &HashSet::new());
        let id = |n: u32| envelope(n).id;
        assert_eq!((row_of(&mails, &folded, &[id(2)]), row_of(&mails, &folded, &[id(3)])), (Some(1), Some(0)));
        // Inside a folded conversation, the line of the conversation
        assert_eq!((row_of(&mails, &folded, &[id(1)]), row_of(&mails, &folded, &[id(9)]), row_of(&mails, &folded, &[])), (Some(0), None, None));
    }
}
