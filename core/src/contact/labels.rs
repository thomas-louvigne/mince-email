//! The list of the contacts, as it is or under their labels, each one folded or open.

use super::{Contact, ContactId};
use crate::names::fold;
use std::borrow::Borrow;
use std::collections::BTreeSet;

/// A line of the list; the contacts without a label are under an empty one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Row<C> { Label { label: String, count: usize, open: bool }, Contact { label: String, contact: C } }

/// What a line is, whatever its place: a label, and the contact when it is one.
pub type Spot = (String, Option<ContactId>);

impl<C: Borrow<Contact>> Row<C> {
    pub fn contact(&self) -> Option<&Contact> { match self { Row::Contact { contact, .. } => Some(contact.borrow()), Row::Label { .. } => None } }

    pub fn spot(&self) -> Spot { match self { Row::Label { label, .. } => (label.clone(), None), Row::Contact { label, contact } => (label.clone(), Some(contact.borrow().id.clone())) } }

    pub fn owned(self) -> Row<Contact> {
        match self { Row::Label { label, count, open } => Row::Label { label, count, open }, Row::Contact { label, contact } => Row::Contact { label, contact: contact.borrow().clone() } }
    }
}

/// The contacts one after the other.
pub fn plain<'a>(found: &[&'a Contact]) -> Vec<Row<&'a Contact>> { found.iter().map(|c| Row::Contact { label: String::new(), contact: *c }).collect() }

/// The contacts under their labels, in the order of the alphabet, those without one at the end.
/// One with several labels is under each. Only the labels of `open` show theirs; none given: all do.
pub fn grouped<'a>(found: &[&'a Contact], open: Option<&BTreeSet<String>>) -> Vec<Row<&'a Contact>> {
    let mut labels: Vec<&str> = found.iter().flat_map(|c| c.labels.iter().map(String::as_str)).collect();
    labels.sort_unstable();
    labels.dedup();
    labels.sort_by_cached_key(|l| fold(l));
    let groups = labels.into_iter().map(|l| (l, found.iter().filter(|c| c.labels.iter().any(|own| own == l)).copied().collect::<Vec<_>>()));
    let none = ("", found.iter().filter(|c| c.labels.is_empty()).copied().collect::<Vec<_>>());
    groups.chain([none]).filter(|(_, all)| !all.is_empty()).flat_map(|(label, all)| {
        let open = open.is_none_or(|o| o.contains(label));
        let head = Row::Label { label: label.to_string(), count: all.len(), open };
        [head].into_iter().chain(all.into_iter().filter(move |_| open).map(move |contact| Row::Contact { label: label.to_string(), contact }))
    }).collect()
}

/// The place of `at` in `rows`: itself, else the same contact elsewhere, else its label. Nothing
/// of it there: the first line, or the first contact when some are `looked_for`.
pub fn place<C: Borrow<Contact>>(rows: &[Row<C>], at: Option<&Spot>, looked_for: bool) -> usize {
    let find = |fits: &dyn Fn(&Spot) -> bool| rows.iter().position(|r| fits(&r.spot()));
    at.and_then(|at| find(&|s| s == at).or_else(|| find(&|s| s.1.is_some() && s.1 == at.1)).or_else(|| find(&|s| s.1.is_none() && s.0 == at.0)))
        .or_else(|| find(&|s| looked_for && s.1.is_some())).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(name: &str, labels: &[&str]) -> Contact {
        Contact { id: ContactId { book: "b".into(), href: name.into() }, name: name.into(), labels: labels.iter().map(|l| l.to_string()).collect(), ..Contact::default() }
    }

    fn told(rows: &[Row<&Contact>]) -> Vec<String> {
        rows.iter().map(|r| match r { Row::Label { label, count, open } => format!("{label} {count} {open}"), Row::Contact { label, contact } => format!("{label}/{}", contact.name) }).collect()
    }

    #[test]
    fn under_their_labels() {
        let all = [contact("Ann", &["work", "Élus"]), contact("Bob", &[]), contact("Cid", &["work"])];
        let found: Vec<&Contact> = all.iter().collect();
        assert_eq!(told(&grouped(&found, None)), ["Élus 1 true", "Élus/Ann", "work 2 true", "work/Ann", "work/Cid", " 1 true", "/Bob"]);
        assert_eq!(told(&grouped(&found, Some(&BTreeSet::new()))), ["Élus 1 false", "work 2 false", " 1 false"]);
        assert_eq!(told(&grouped(&found, Some(&["work".to_string()].into()))), ["Élus 1 false", "work 2 true", "work/Ann", "work/Cid", " 1 false"]);
        assert_eq!(told(&plain(&found)), ["/Ann", "/Bob", "/Cid"]);
        assert!(grouped(&[], None).is_empty());
    }

    #[test]
    fn found_again() {
        let all = [contact("Ann", &["a", "b"]), contact("Bob", &["b"])];
        let found: Vec<&Contact> = all.iter().collect();
        let (open, half) = (grouped(&found, None), grouped(&found, Some(&["a".to_string()].into())));
        // The second line of Ann is not the first
        let second = open[3].spot();
        assert_eq!((second.0.as_str(), place(&open, Some(&second), false), place(&half, Some(&second), false)), ("b", 3, 1));
        // Its label folded over it, or nothing left of it
        assert_eq!((place(&half, Some(&open[4].spot()), false), place(&plain(&found), Some(&open[4].spot()), false)), (2, 1));
        assert_eq!((place(&open, None, false), place(&open, None, true), place(&open[..0], None, true)), (0, 1, 0));
        assert!(open[0].contact().is_none() && open[1].clone().owned().contact() == Some(&all[0]) && open[0].clone().owned().spot() == open[0].spot());
    }
}
