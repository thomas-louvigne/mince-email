//! Mails grouped by conversation, from the messages they say they answer.

use crate::mail::Envelope;
use std::collections::HashMap;

/// A conversation: the places of its mails in the list given, the oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread(pub Vec<usize>);

impl Thread {
    /// The place of its last mail.
    pub fn last(&self) -> usize { self.0.last().copied().unwrap_or_default() }
}

/// The conversations of `mails`, the one with the latest mail first. Two mails
/// are in the same one when one answers the other, or both the same message
/// (even one that is not there).
pub fn group(mails: &[Envelope]) -> Vec<Thread> {
    let mut parent: Vec<usize> = (0..mails.len()).collect();
    let mut known: HashMap<&str, usize> = HashMap::new();
    for (i, m) in mails.iter().enumerate() {
        for id in m.references.iter().chain([&m.message_id]).filter(|id| !id.is_empty()) {
            match known.get(id.as_str()) {
                Some(&j) => { let (a, b) = (root(&mut parent, i), root(&mut parent, j)); parent[a] = b; }
                None => { known.insert(id, i); }
            }
        }
    }
    let mut threads: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..mails.len() { threads.entry(root(&mut parent, i)).or_default().push(i); }
    let mut threads: Vec<Thread> = threads.into_values().map(|mut t| { t.sort_by_key(|&i| (mails[i].date, i)); Thread(t) }).collect();
    threads.sort_by_key(|t| std::cmp::Reverse((mails[t.last()].date, t.last())));
    threads
}

/// The first of the group of `i`, the way to it shortened.
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Every mail on its own, the latest first.
pub fn flat(mails: &[Envelope]) -> Vec<Thread> {
    let mut all: Vec<usize> = (0..mails.len()).collect();
    all.sort_by_key(|&i| std::cmp::Reverse((mails[i].date, i)));
    all.into_iter().map(|i| Thread(vec![i])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::envelope;

    fn mail(id: &str, references: &[&str], date: i64) -> Envelope {
        Envelope { message_id: id.into(), references: references.iter().map(|r| r.to_string()).collect(), date, ..envelope(1) }
    }

    #[test]
    fn answers_go_with_what_they_answer() {
        let mails = [mail("a", &[], 10), mail("b", &[], 20), mail("c", &["a"], 30), mail("d", &["a", "c"], 40)];
        assert_eq!(group(&mails), [Thread(vec![0, 2, 3]), Thread(vec![1])]);
        assert_eq!(flat(&mails).iter().map(Thread::last).collect::<Vec<_>>(), [3, 2, 1, 0]);
    }

    #[test]
    fn answers_to_a_missing_mail_go_together() {
        let mails = [mail("x", &["gone"], 20), mail("y", &["gone"], 10), mail("", &[], 5), mail("", &[], 6)];
        assert_eq!(group(&mails), [Thread(vec![1, 0]), Thread(vec![3]), Thread(vec![2])]);
        assert_eq!(group(&[]), []);
    }
}
