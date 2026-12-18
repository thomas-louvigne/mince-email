//! Mails grouped by conversation, from the messages they say they answer.

use crate::mail::Envelope;
use std::collections::{HashMap, HashSet};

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
    let mut threads: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, t) in groups(mails.iter().map(ids)).into_iter().enumerate() { threads.entry(t).or_default().push(i); }
    let mut threads: Vec<Thread> = threads.into_values().map(|mut t| { t.sort_by_key(|&i| (mails[i].date, i)); Thread(t) }).collect();
    threads.sort_by_key(|t| std::cmp::Reverse((mails[t.last()].date, t.last())));
    threads
}

/// The mail and those it answers.
fn ids(m: &Envelope) -> impl Iterator<Item = &str> { m.references.iter().chain([&m.message_id]).map(String::as_str).filter(|id| !id.is_empty()) }

/// The group of each of these sets of ids: those that share one are together.
fn groups<'a>(sets: impl Iterator<Item = impl Iterator<Item = &'a str>>) -> Vec<usize> {
    let mut parent: Vec<usize> = vec![];
    let mut known: HashMap<&str, usize> = HashMap::new();
    for (i, set) in sets.enumerate() {
        parent.push(i);
        for id in set {
            match known.get(id) {
                Some(&j) => { let (a, b) = (root(&mut parent, i), root(&mut parent, j)); parent[a] = b; }
                None => { known.insert(id, i); }
            }
        }
    }
    (0..parent.len()).map(|i| root(&mut parent, i)).collect()
}

/// The answers of every folder, each as its ids and those it answers: they tell that two
/// mails are in the same conversation when what is between them is elsewhere.
pub struct Links(pub Vec<Vec<String>>);

impl Links {
    /// The conversation of each id.
    fn known(&self) -> HashMap<&str, usize> {
        let groups = groups(self.0.iter().map(|l| l.iter().map(String::as_str)));
        self.0.iter().zip(groups).flat_map(|(l, g)| l.iter().map(move |id| (id.as_str(), g))).collect()
    }

    /// Each mail made to answer one same message of its conversation, for `group` to find it.
    pub fn join(&self, mails: &mut [Envelope]) {
        let known = self.known();
        for m in mails {
            let Some(first) = ids(m).find_map(|id| known.get(id)).and_then(|&g| self.0[g].first()) else { continue };
            if !ids(m).any(|id| id == first) { m.references.push(first.clone()); }
        }
    }

    /// The ids of the whole conversation of `e`.
    pub fn whole<'a>(&'a self, e: &'a Envelope) -> HashSet<&'a str> {
        let known = self.known();
        let here: HashSet<usize> = ids(e).filter_map(|id| known.get(id).copied()).collect();
        known.into_iter().filter(|(_, g)| here.contains(g)).map(|(id, _)| id).chain(ids(e)).collect()
    }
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

    #[test]
    fn what_is_between_two_mails_is_elsewhere() {
        // `c` answers `b`, in another folder, which answers `a`
        let mut mails = [mail("a", &["gone"], 10), mail("c", &["b"], 30), mail("z", &[], 5), mail("", &[], 1)];
        assert_eq!(group(&mails).len(), 4);
        let links = Links([vec!["a", "gone"], vec!["c", "b"], vec!["b", "gone"], vec!["y", "x"]].map(|l| l.into_iter().map(String::from).collect()).to_vec());
        assert_eq!(links.whole(&mails[1]), HashSet::from(["a", "b", "c", "gone"]));
        assert_eq!(links.whole(&mails[2]), HashSet::from(["z"]));
        links.join(&mut mails);
        assert_eq!(group(&mails), [Thread(vec![0, 1]), Thread(vec![2]), Thread(vec![3])]);
        assert!(mails[2].references.is_empty() && mails[3].references.is_empty());
    }
}
