//! The lines of the list of the mails: a conversation is one line, unfolded on demand.

use crate::mail::Envelope;
use crate::threads::{flat, group};
use std::collections::HashSet;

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
    }
}
