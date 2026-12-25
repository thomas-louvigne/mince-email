//! The labels of a contact as they are typed: with commas between, those in use proposed.
//! A comma that is in a label is written `\,`.

use super::Contact;
use crate::names::fold;

/// How many are proposed at once.
const MOST: usize = 8;

fn escaped(label: &str) -> String { label.replace('\\', "\\\\").replace(',', "\\,") }

/// Each piece of the field with where it starts.
fn cut(field: &str) -> Vec<(usize, String)> {
    let mut all = vec![(0, String::new())];
    let mut chars = field.char_indices();
    while let Some((i, c)) = chars.next() {
        let c = match c {
            ',' => { all.push((i + 1, String::new())); continue; }
            '\\' => chars.next().map_or('\\', |(_, c)| c),
            c => c,
        };
        if let Some((_, piece)) = all.last_mut() { piece.push(c); }
    }
    all
}

/// `labels` in the field.
pub fn joined(labels: &[String]) -> String { labels.iter().map(|l| escaped(l)).collect::<Vec<_>>().join(", ") }

/// The labels of the field, each one once.
pub fn labels(field: &str) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for (_, l) in cut(field) {
        let l = l.trim().to_string();
        if !l.is_empty() && !all.contains(&l) { all.push(l); }
    }
    all
}

/// The labels in use that fit what is typed at the end of `field`, those that begin so first, then
/// the most used; not those already in it. All of them when nothing is typed yet.
pub fn suggestions(contacts: &[Contact], field: &str) -> Vec<String> {
    let mut pieces = cut(field);
    let typed = fold(pieces.pop().unwrap_or_default().1.trim());
    let taken: Vec<String> = pieces.iter().map(|(_, l)| l.trim().to_string()).collect();
    let mut found: Vec<(&str, usize)> = vec![];
    let mut own: Vec<&str> = contacts.iter().flat_map(|c| &c.labels).map(String::as_str).filter(|l| !taken.iter().any(|t| t == l)).collect();
    own.sort_unstable();
    for l in own { match found.last_mut() { Some((last, count)) if *last == l => *count += 1, _ => found.push((l, 1)) } }
    let mut found: Vec<(bool, std::cmp::Reverse<usize>, String, &str)> = found.into_iter().map(|(l, count)| (l, count, fold(l))).filter(|(_, _, f)| f.contains(&typed))
        .map(|(l, count, f)| (!f.starts_with(&typed), std::cmp::Reverse(count), f, l)).collect();
    found.sort();
    // The only one, already whole
    if let [(_, _, _, only)] = found.as_slice() && cut(field).last().is_some_and(|(_, l)| l.trim() == *only) { return vec![]; }
    found.into_iter().take(MOST).map(|(_, _, _, l)| l.to_string()).collect()
}

/// `field` with `label` in place of what was typed, ready for another one.
pub fn completed(field: &str, label: &str) -> String {
    let before = field[..cut(field).last().map_or(0, |(at, _)| *at)].trim_end();
    format!("{before}{}{}, ", if before.is_empty() { "" } else { " " }, escaped(label))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Contact> { [&["Amis", "Vélo, club"][..], &["Vieux amis", "Équipe"], &["Équipe"], &[]].map(|l| Contact { labels: l.iter().map(|l| l.to_string()).collect(), ..Contact::default() }).into() }

    #[test]
    fn typed_and_read_again() {
        let own = ["Vélo, club", "a\\b", "Amis"].map(String::from);
        assert_eq!(joined(&own), "Vélo\\, club, a\\\\b, Amis");
        assert_eq!(labels(&joined(&own)), own);
        assert_eq!(labels(" Amis,, Équipe ,Amis, "), ["Amis", "Équipe"]);
        assert!(labels(" , ").is_empty() && labels("").is_empty());
        assert_eq!(labels("a\\"), ["a\\"]);
    }

    #[test]
    fn proposed_and_taken() {
        let find = |f: &str| suggestions(&all(), f);
        assert_eq!(find(""), ["Équipe", "Amis", "Vélo, club", "Vieux amis"]);
        assert_eq!(find("AMI"), ["Amis", "Vieux amis"]);
        assert_eq!(find("Équipe, e"), ["Vélo, club", "Vieux amis"]);
        assert_eq!(find("Amis, Équipe, Vélo\\, club, "), ["Vieux amis"]);
        // Nothing to propose for one that is new, or already whole
        for nothing in ["zzz", "Équipe", "Amis, Équipe"] { assert!(find(nothing).is_empty(), "{nothing}"); }
        assert_eq!(completed("Amis,vel", "Vélo, club"), "Amis, Vélo\\, club, ");
        assert_eq!(completed("am", "Amis"), "Amis, ");
        assert_eq!(labels(&completed("Vélo\\, club, am", "Amis")), ["Vélo, club", "Amis"]);
    }
}
