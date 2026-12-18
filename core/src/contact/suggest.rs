//! The recipients of a mail proposed as they are typed, from the contacts.

use super::Contact;
use crate::mail::parse_addresses;
use crate::names::fold;

/// How many are proposed at once.
const MOST: usize = 6;

/// Where the recipient being typed starts: after the last separator that is not in quotes.
// shortcut: always the last one of the field; to follow the cursor if recipients are often put before others
fn start(field: &str) -> usize {
    let (mut quoted, mut escaped, mut at) = (false, false, 0);
    for (i, c) in field.char_indices() {
        match c { '"' if !escaped => quoted = !quoted, ',' | ';' if !quoted => at = i + 1, _ => {} }
        escaped = c == '\\' && !escaped;
    }
    at
}

/// The recipients that fit what is typed at the end of `field`, those whose name or address
/// begins so first; not those already in it.
pub fn suggestions(contacts: &[Contact], field: &str) -> Vec<String> {
    let (before, typed) = field.split_at(start(field));
    let words: Vec<String> = fold(typed).split_whitespace().map(String::from).collect();
    if words.is_empty() || typed.trim_end().ends_with('>') { return vec![]; }
    let mut taken: Vec<String> = parse_addresses(before).unwrap_or_default().into_iter().map(|a| a.email.to_lowercase()).collect();
    let mut found: Vec<(bool, String)> = vec![];
    for (c, e) in contacts.iter().flat_map(|c| c.emails.iter().map(move |e| (c, e.value.as_str()))) {
        if parse_addresses(e).is_err() { continue; }
        let all = fold(&format!("{} {} {e}", c.shown(), c.organization));
        if !words.iter().all(|w| all.contains(w.as_str())) || taken.contains(&e.to_lowercase()) { continue; }
        taken.push(e.to_lowercase());
        let begins = words.iter().all(|w| all.split([' ', '-', '.', '\'']).any(|part| part.starts_with(w.as_str())));
        found.push((!begins, c.recipient(e)));
    }
    found.sort_by_key(|(later, _)| *later);
    found.into_iter().take(MOST).map(|(_, r)| r).collect()
}

/// Whether the first one is chosen without asking: not over an address already whole, which
/// may be that of someone else.
pub fn is_chosen(field: &str) -> bool { parse_addresses(&field[start(field)..]).is_err() }

/// `field` with `recipient` in place of what was typed, ready for another one.
pub fn completed(field: &str, recipient: &str) -> String {
    let before = field[..start(field)].trim_end();
    format!("{before}{}{recipient}, ", if before.is_empty() { "" } else { " " })
}

#[cfg(test)]
mod tests {
    use super::super::Labeled;
    use super::*;

    fn contact(name: &str, emails: &[&str]) -> Contact { Contact { name: name.into(), emails: emails.iter().map(|e| Labeled { kind: String::new(), value: e.to_string() }).collect(), ..Contact::default() } }

    fn all() -> Vec<Contact> { vec![contact("Joanna", &["jo@x.org"]), contact("Anna Lée", &["anna@x.org", "a.lee@work.org"]), contact("Lee, Bob", &["bob@x.org"]), contact("Phone only", &["phone"]), contact("Twice", &["ANNA@x.org"])] }

    #[test]
    fn found_by_name_or_address() {
        let find = |f: &str| suggestions(&all(), f);
        assert_eq!(find("ann"), ["Anna Lée <anna@x.org>", "Anna Lée <a.lee@work.org>", "Joanna <jo@x.org>"]);
        assert_eq!(find("LEE ann"), ["Anna Lée <anna@x.org>", "Anna Lée <a.lee@work.org>"]);
        assert_eq!(find("work"), ["Anna Lée <a.lee@work.org>"]);
        for nothing in ["", "  ", "phone", "zzz", "Bob <bob@x.org>", "bob, "] { assert!(find(nothing).is_empty(), "{nothing}"); }
    }

    #[test]
    fn several_in_a_field() {
        let field = "\"Lee, Bob\" <bob@x.org>, anna@x.org; lee";
        assert_eq!(suggestions(&all(), field), ["Anna Lée <a.lee@work.org>"]);
        assert_eq!(completed(field, "X <x@x>"), "\"Lee, Bob\" <bob@x.org>, anna@x.org; X <x@x>, ");
        assert_eq!(completed(" an", &suggestions(&all(), "bob")[0]), "\"Lee, Bob\" <bob@x.org>, ");
    }

    #[test]
    fn a_whole_address_is_left_alone() {
        assert!(is_chosen("a@x.org, ann") && is_chosen("ann@") && !is_chosen("ann@x.org"));
    }
}
