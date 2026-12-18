//! A contact made from a mail: what it tells of who wrote it.

use super::Typed;
use crate::mail::Address;

/// Whether a program writes from this address: no one reads the answers.
pub fn is_automatic(email: &str) -> bool {
    let name: String = email.split('@').next().unwrap_or_default().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    ["noreply", "donotreply", "nepasrepondre", "mailerdaemon", "postmaster", "bounce"].iter().any(|n| name.contains(n))
}

/// The sender `from` of a mail that says `text`.
pub fn of(from: &Address, text: &str) -> Typed {
    let (first, last) = names(&from.name);
    Typed { first, last, emails: from.email.clone(), phones: phone(text).unwrap_or_default(), ..Typed::default() }
}

/// First and last names: `Ann Lee`, `Lee, Ann`, `LEE Ann`.
fn names(shown: &str) -> (String, String) {
    let shown = shown.trim().trim_matches(['"', '\'']).trim();
    if shown.contains('@') { return Default::default(); }
    if let Some((last, first)) = shown.split_once(',') { return (first.trim().into(), last.trim().into()); }
    let words: Vec<&str> = shown.split_whitespace().collect();
    let is_upper = |w: &&&str| w.chars().count() > 1 && !w.chars().any(char::is_lowercase);
    let upper = words.iter().take_while(is_upper).count();
    if upper > 0 && upper < words.len() && !words[upper..].iter().any(|w| is_upper(&w)) { return (words[upper..].join(" "), words[..upper].join(" ")); }
    match words.split_first() { Some((first, last)) => (first.to_string(), last.join(" ")), None => Default::default() }
}

/// The lines a signature may have.
const SIGNATURE: usize = 12;

/// The number in the signature: at the end of what the sender wrote, before the mail quoted.
fn phone(text: &str) -> Option<String> {
    let is_quote = |l: &str| {
        let l = l.trim().to_lowercase();
        l.starts_with('>') || l.starts_with("#+begin_quote") || l.starts_with("-----") || l.starts_with("_____") || l.starts_with("from:") || l.starts_with("de :") || l.ends_with("wrote:") || l.ends_with("a écrit :") || l.ends_with("a écrit\u{a0}:")
    };
    let own: Vec<&str> = text.lines().take_while(|l| !is_quote(l)).filter(|l| !l.trim().is_empty()).collect();
    own[own.len().saturating_sub(SIGNATURE)..].iter().filter(|l| !l.to_lowercase().contains("fax")).find_map(|l| number(l))
}

/// A phone number in a line: from `0` or `+`, of 9 to 13 digits.
fn number(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let free = i == 0 || !(chars[i - 1].is_alphanumeric() || "/=_-.".contains(chars[i - 1]));
        let end = i + chars[i..].iter().take_while(|c| c.is_ascii_digit() || " \u{a0}.-()+".contains(**c)).count();
        if free && matches!(chars[i], '0' | '+') {
            let found: String = chars[i..end].iter().collect::<String>().replace('\u{a0}', " ");
            let digits = found.chars().filter(char::is_ascii_digit).count();
            // A letter or `:` after it: a reference, an hour
            if (9..=13).contains(&digits) && !chars.get(end).is_some_and(|c| c.is_alphanumeric() || *c == ':') { return Some(found.trim_end_matches([' ', '.', '-', '(', '+']).into()); }
        }
        // A number not taken is passed whole
        i = if chars[i].is_ascii_digit() || chars[i] == '+' { end } else { i + 1 };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_as_they_sign() {
        for (shown, first, last) in [("Ann Lee", "Ann", "Lee"), ("Lee, Ann", "Ann", "Lee"), ("DE LA TOUR Ann", "Ann", "DE LA TOUR"), ("Ann", "Ann", ""), ("ACME", "ACME", ""), ("ann@x.org", "", ""), ("", "", ""), ("'Ann van Lee'", "Ann", "van Lee")] {
            assert_eq!(names(shown), (first.into(), last.into()), "{shown}");
        }
        let t = of(&Address::new("Ann Lee", "ann@x.org"), "Hello\n\nAnn\nTel: 06 12 34 56 78");
        assert_eq!((t.first.as_str(), t.emails.as_str(), t.phones.as_str()), ("Ann", "ann@x.org", "06 12 34 56 78"));
        assert!(t.check().is_ok() && of(&Address::new("", "a@x.org"), "").check().is_ok());
    }

    #[test]
    fn the_number_of_the_signature() {
        for (text, number) in [
            ("Ann | +33 (0)6 12 34 56 78 | Lyon", Some("+33 (0)6 12 34 56 78")), ("Fax 01 02 03 04 05\nT. 01.02.03.04.06.", Some("01.02.03.04.06")),
            ("Hi\n\nOn Monday Bob wrote:\n> 06 12 34 56 78", None), ("On 02.03.2026 10:30", None), ("https://x.org/0612345678", None), ("ref A0612345678", None), ("12 rue, 69000 Lyon", None), ("", None),
        ] { assert_eq!(phone(text).as_deref(), number, "{text}"); }
        let long = format!("06 12 34 56 78\n{}", "a line\n".repeat(20));
        assert_eq!(phone(&long), None);
    }

    #[test]
    fn programs_are_no_contacts() {
        for (email, is) in [("no-reply@x.org", true), ("noreply+1@x.org", true), ("ne-pas-repondre@x.fr", true), ("MAILER-DAEMON@x.org", true), ("ann@noreply.org", false), ("info@x.org", false)] { assert_eq!(is_automatic(email), is, "{email}"); }
    }
}
