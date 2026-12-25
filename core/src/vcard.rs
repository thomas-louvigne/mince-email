//! The cards of the contacts (vCard 3 and 4). A card is changed line by line: what
//! is not shown here (photos, fields of other programs) stays as it was.
// shortcut: vCard 2.1 (quoted-printable) is read as it is written, to be decoded if a server still sends it

pub mod csv;
mod place;

use crate::contact::{label_field, pieces, Contact, ContactId, Labeled, Typed};

/// A property: `item1.TEL;TYPE=home:+33…`
#[derive(Debug, Clone, PartialEq)]
struct Line { group: String, name: String, params: String, value: String }

impl Line {
    fn read(text: &str) -> Option<Self> {
        let mut quoted = false;
        let colon = text.char_indices().find(|(_, c)| { if *c == '"' { quoted = !quoted; } *c == ':' && !quoted })?.0;
        let (head, value) = (&text[..colon], &text[colon + 1..]);
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        let (group, name) = name.rsplit_once('.').unwrap_or(("", name));
        Some(Self { group: group.into(), name: name.to_ascii_uppercase(), params: params.into(), value: value.into() })
    }

    fn new(name: &str, value: String) -> Self { Self { group: String::new(), name: name.into(), params: String::new(), value } }

    fn write(&self) -> String {
        let group = if self.group.is_empty() { String::new() } else { format!("{}.", self.group) };
        let params = if self.params.is_empty() { String::new() } else { format!(";{}", self.params) };
        format!("{group}{}{params}:{}", self.name, self.value)
    }

    /// Its value as it is shown.
    fn shown(&self) -> String {
        let text = unescape(&self.value);
        let text = text.strip_prefix("tel:").or(text.strip_prefix("mailto:")).unwrap_or(&text);
        text.trim().to_string()
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c { '\\' => match chars.next() { Some('n' | 'N') => out.push('\n'), Some(c) => out.push(c), None => out.push('\\') }, c => out.push(c) }
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        match c { '\n' => out.push_str("\\n"), '\\' | ',' | ';' => { out.push('\\'); out.push(c); } c if c.is_control() => {} c => out.push(c) }
    }
    out
}

/// The parts of a value made of several, as they are written.
fn parts(value: &str) -> Vec<String> { cut(value, ';') }

/// `value` cut at each `mark` that is not escaped.
fn cut(value: &str, mark: char) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut escaped = false;
    for c in value.chars() {
        if c == mark && !escaped { all.push(String::new()); } else if let Some(p) = all.last_mut() { p.push(c); }
        escaped = c == '\\' && !escaped;
    }
    all
}

fn lines(card: &str) -> Vec<Line> {
    let mut whole: Vec<String> = vec![];
    for l in card.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        // A line too long goes on after a blank
        match (l.strip_prefix([' ', '\t']), whole.last_mut()) { (Some(rest), Some(last)) => last.push_str(rest), _ => whole.push(l.into()) }
    }
    whole.iter().filter_map(|l| Line::read(l)).collect()
}

fn written(lines: &[Line]) -> String {
    let mut out = String::new();
    for l in lines {
        let mut width = 0;
        for c in l.write().chars() {
            if width + c.len_utf8() > 74 { out.push_str("\r\n "); width = 1; }
            out.push(c);
            width += c.len_utf8();
        }
        out.push_str("\r\n");
    }
    out
}

/// What a number or an address is: the name the user gave, else its type.
fn kind(line: &Line, all: &[Line]) -> String {
    let own = all.iter().find(|l| !line.group.is_empty() && l.group == line.group && l.name == "X-ABLABEL").map(|l| l.shown());
    if let Some(own) = own { return own.trim_start_matches("_$!<").trim_end_matches(">!$_").to_string(); }
    let types = line.params.to_ascii_lowercase();
    let has = |wanted: &[&str]| types.split([';', ',', '=', '"']).any(|t| wanted.contains(&t));
    if has(&["cell", "mobile", "iphone"]) { "cell" } else if has(&["home"]) { "home" } else if has(&["work"]) { "work" } else { "" }.into()
}

/// The contact of a card; none for a group of contacts or something else.
pub fn read(id: ContactId, card: &str) -> Option<Contact> {
    let all = lines(card);
    if !all.iter().any(|l| l.name == "BEGIN" && l.value.trim().eq_ignore_ascii_case("vcard")) { return None; }
    if all.iter().any(|l| matches!(l.name.as_str(), "KIND" | "X-ADDRESSBOOKSERVER-KIND") && l.value.trim().eq_ignore_ascii_case("group")) { return None; }
    let first_of = |name: &str| all.iter().find(|l| l.name == name);
    let text = |name: &str| first_of(name).map(Line::shown).unwrap_or_default();
    let labeled = |name: &str, values: fn(&Line) -> Vec<String>| all.iter().filter(|l| l.name == name).flat_map(|l| values(l).into_iter().map(|value| Labeled { kind: kind(l, &all), value })).filter(|l| !l.value.is_empty()).collect::<Vec<_>>();
    // Google writes several in one property, as `a ::: b`
    let several = |l: &Line| l.shown().split(":::").map(|v| v.trim().to_string()).collect::<Vec<_>>();
    let piece = |name: &str, i: usize| first_of(name).and_then(|l| parts(&l.value).get(i).map(|p| unescape(p).trim().to_string())).unwrap_or_default();
    let (mut first, last, organization, name) = (piece("N", 1), piece("N", 0), piece("ORG", 0), text("FN"));
    if first.is_empty() && last.is_empty() && name != organization { first = name.clone(); }
    let name = if name.is_empty() { format!("{first} {last}").trim().to_string() } else { name };
    let emails = |l: &Line| l.shown().split(":::").flat_map(pieces).collect::<Vec<_>>();
    let address = |l: &Line| vec![parts(&l.value).iter().map(|p| unescape(p).trim().to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")];
    let mut labels: Vec<String> = vec![];
    for l in all.iter().filter(|l| l.name == "CATEGORIES").flat_map(|l| cut(&l.value, ',')) {
        let l = unescape(&l).trim().to_string();
        if !l.is_empty() && !labels.contains(&l) { labels.push(l); }
    }
    Some(Contact { id, name, first, last, organization, emails: labeled("EMAIL", emails), phones: labeled("TEL", several), addresses: labeled("ADR", address), birthday: first_of("BDAY").map(place::born).unwrap_or_default(), nickname: text("NICKNAME"), job: text("TITLE"), websites: labeled("URL", |l| vec![l.shown()]), places: all.iter().filter(|l| l.name == "ADR").map(place::read).collect(), note: text("NOTE"), labels })
}

/// A new card.
pub fn new(uid: &str, typed: &Typed) -> String { edit(&format!("BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{uid}\r\nN:;;;;\r\nEND:VCARD\r\n"), typed) }

/// `card` with what was typed.
pub fn edit(card: &str, typed: &Typed) -> String {
    let was = read(ContactId::default(), card).unwrap_or_default();
    let mut all = lines(card);
    let t = |s: &str| s.trim().to_string();
    let (first, last, organization, note) = (t(&typed.first), t(&typed.last), t(&typed.organization), typed.note.trim().replace('\r', ""));
    let named = (&first, &last) != (&was.first, &was.last);
    if named { set_parts(&mut all, "N", &[&last, &first]); }
    if organization != was.organization { set_parts(&mut all, "ORG", &[&organization]); }
    // Left as it was, a number with a comma in it is not cut
    let before = Typed::of(&was);
    if typed.emails != before.emails { set_all(&mut all, "EMAIL", &pieces(&typed.emails)); }
    if typed.phones != before.phones { set_all(&mut all, "TEL", &pieces(&typed.phones)); }
    if typed.websites != before.websites { set_all(&mut all, "URL", &pieces(&typed.websites)); }
    if typed.nickname.trim() != was.nickname { set(&mut all, "NICKNAME", escape(&typed.nickname)); }
    if typed.job.trim() != was.job { set(&mut all, "TITLE", escape(&typed.job)); }
    if typed.birthday != before.birthday { place::set_born(&mut all, &typed.birthday); }
    place::edit(&mut all, &typed.places);
    let labels = label_field::labels(&typed.labels);
    if labels != was.labels { set_labels(&mut all, &labels); }
    if note != was.note { set(&mut all, "NOTE", escape(&note)); }
    // The name shown follows the names, and what stands for them when there are none
    if named || (first.is_empty() && last.is_empty()) || was.name.is_empty() {
        let full = t(&format!("{first} {last}"));
        let shown = [full, organization].into_iter().chain(pieces(&typed.emails)).chain(pieces(&typed.phones)).find(|s| !s.is_empty()).unwrap_or_default();
        set(&mut all, "FN", escape(&shown));
    }
    written(&all)
}

fn insert(all: &mut Vec<Line>, line: Line) {
    let end = all.iter().rposition(|l| l.name == "END").unwrap_or(all.len());
    all.insert(end, line);
}

/// The first property `name` given `value`; taken away when it is empty.
fn set(all: &mut Vec<Line>, name: &str, value: String) {
    match all.iter().position(|l| l.name == name) {
        Some(i) if value.is_empty() && name != "FN" => { all.remove(i); }
        Some(i) => all[i].value = value,
        None if value.is_empty() => {}
        None => insert(all, Line::new(name, value)),
    }
}

/// The labels, all in the first property that has some.
fn set_labels(all: &mut Vec<Line>, labels: &[String]) {
    let mut first = true;
    all.retain(|l| l.name != "CATEGORIES" || std::mem::take(&mut first));
    set(all, "CATEGORIES", labels.iter().map(|l| escape(l)).collect::<Vec<_>>().join(","));
}

/// The first parts of the property `name` changed, the others kept.
fn set_parts(all: &mut Vec<Line>, name: &str, values: &[&String]) {
    let mut now = all.iter().find(|l| l.name == name).map(|l| parts(&l.value)).unwrap_or_default();
    if now.len() < values.len() { now.resize(values.len(), String::new()); }
    for (p, v) in now.iter_mut().zip(values) { *p = escape(v); }
    // `N` is always there
    let empty = name != "N" && now.iter().all(String::is_empty);
    set(all, name, if empty { String::new() } else { now.join(";") });
}

/// The properties without a name taken out, with the names the user gave to them, by their groups.
fn forget(all: &mut Vec<Line>, gone: &[String]) { all.retain(|l| !l.name.is_empty() && !(l.name.starts_with("X-AB") && !l.group.is_empty() && gone.contains(&l.group))); }

/// The properties `name` are `values`: those known keep their line, one corrected keeps its kind.
fn set_all(all: &mut Vec<Line>, name: &str, values: &[String]) {
    let known: Vec<String> = all.iter().filter(|l| l.name == name).map(Line::shown).collect();
    let mut new = values.iter().filter(|v| !known.contains(v)).cloned();
    let mut gone = vec![];
    for l in all.iter_mut().filter(|l| l.name == name) {
        if values.contains(&l.shown()) { continue; }
        match new.next() {
            Some(v) => l.value = format!("{}{}", ["tel:", "mailto:"].into_iter().find(|p| l.value.starts_with(p)).unwrap_or_default(), escape(&v)),
            None => { gone.push(l.group.clone()); l.name.clear(); }
        }
    }
    forget(all, &gone);
    for v in new { insert(all, Line::new(name, escape(&v))); }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:u1\r\nFN:Dr Ann Lee\r\nN:Lee;Ann;Mary;Dr;\r\nORG:Vélos\\, SA;Atelier\r\n\
EMAIL;TYPE=INTERNET,HOME:ann@x.org\r\nitem1.EMAIL;TYPE=INTERNET:ann@club.org\r\nitem1.X-ABLabel:Club\r\nTEL;TYPE=\"cell,voice\";VALUE=uri:tel:+33 6 12\r\nTEL;TYPE=WORK:01 23\r\n\
ADR;TYPE=home:;;1 rue\\nHaute;Lyon;;69001;France\r\nBDAY:1980-02-03\r\nNOTE:Deux\\nlignes\\; ici\r\nPHOTO;ENCODING=b;TYPE=JPEG:AAAABBBBCCCCDDDDEEEEFFFFGGGGHHHHIIII\r\n JJJJKKKK\r\nX-OTHER:keep\r\nEND:VCARD\r\n";

    fn card(c: &str) -> Contact { read(ContactId::default(), c).unwrap() }
    fn values(all: &[Labeled]) -> Vec<(&str, &str)> { all.iter().map(|l| (l.kind.as_str(), l.value.as_str())).collect() }

    #[test]
    fn a_card_read() {
        let c = card(CARD);
        assert_eq!((c.name.as_str(), c.first.as_str(), c.last.as_str(), c.organization.as_str()), ("Dr Ann Lee", "Ann", "Lee", "Vélos, SA"));
        assert_eq!(values(&c.emails), [("home", "ann@x.org"), ("Club", "ann@club.org")]);
        assert_eq!(values(&c.phones), [("cell", "+33 6 12"), ("work", "01 23")]);
        assert_eq!(values(&c.addresses), [("home", "1 rue\nHaute, Lyon, 69001, France")]);
        assert_eq!((c.birthday.as_str(), c.note.as_str()), ("1980-02-03", "Deux\nlignes; ici"));
        assert_eq!(card("BEGIN:VCARD\nFN:Bob\nEND:VCARD").first, "Bob");
        assert_eq!(card("BEGIN:VCARD\nFN:Shop\nORG:Shop\nEND:VCARD").first, "");
        for not in ["", "BEGIN:VCARD\nX-ADDRESSBOOKSERVER-KIND:group\nEND:VCARD", "BEGIN:VCALENDAR\nEND:VCALENDAR"] { assert!(read(ContactId::default(), not).is_none()); }
    }

    #[test]
    fn labels() {
        let c = CARD.replace("X-OTHER:keep", "CATEGORIES:Amis,Vélo\\, club, ,Amis\r\nitem2.categories:Famille");
        assert_eq!(card(&c).labels, ["Amis", "Vélo, club", "Famille"]);
        assert!(card(CARD).labels.is_empty());
        // They stay on the server when something else changes
        assert_eq!(card(&edit(&c, &Typed { first: "Zoé".into(), ..Typed::of(&card(&c)) })).labels, card(&c).labels);
        // Changed, in one line, a comma in one of them kept
        let after = edit(&c, &Typed { labels: "Vélo\\, club, Équipe".into(), ..Typed::of(&card(&c)) });
        assert_eq!(card(&after).labels, ["Vélo, club", "Équipe"]);
        assert_eq!(lines(&after).len(), lines(&c).len() - 1);
        assert_eq!(lines(&edit(&after, &Typed { labels: " ".into(), ..Typed::of(&card(&after)) })), lines(&CARD.replace("X-OTHER:keep\r\n", "")));
        assert_eq!(card(&new("u", &Typed { first: "Zoé".into(), labels: "Amis".into(), ..Typed::default() })).labels, ["Amis"]);
    }

    #[test]
    fn unchanged_when_nothing_is_typed() {
        for c in [CARD.to_string(), CARD.replace("01 23", "01 23\\,45")] { assert_eq!(lines(&edit(&c, &Typed::of(&card(&c)))), lines(&c)); }
    }

    #[test]
    fn several_in_one_property() {
        let google = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Lee;Ann;;;\r\nFN:Ann\r\nEMAIL;TYPE=HOME:a@x.org ::: b@x.org\r\nEMAIL:c@x.org\\, d@x.org\r\nTEL:01 ::: 02\r\nEND:VCARD\r\n";
        let c = card(google);
        assert_eq!(values(&c.emails), [("home", "a@x.org"), ("home", "b@x.org"), ("", "c@x.org"), ("", "d@x.org")]);
        assert_eq!(values(&c.phones), [("", "01"), ("", "02")]);
        // Written as it was, unless they change: none is lost
        assert_eq!(lines(&edit(google, &Typed::of(&c))), lines(google));
        let after = card(&edit(google, &Typed { emails: "a@x.org, b@x.org, d@x.org".into(), ..Typed::of(&c) }));
        let mut all: Vec<&str> = after.emails.iter().map(|e| e.value.as_str()).collect();
        all.sort_unstable();
        assert_eq!(all, ["a@x.org", "b@x.org", "d@x.org"]);
    }

    #[test]
    fn only_what_is_typed_changes() {
        let typed = Typed { last: "Martin".into(), organization: "Trains; Cie".into(), emails: "ann@x.net, new@x.org".into(), phones: "+33 7 00, 01 23".into(), note: "a\nb, c".into(), ..Typed::of(&card(CARD)) };
        let after = edit(CARD, &typed);
        let c = card(&after);
        assert_eq!((c.name.as_str(), c.organization.as_str(), c.note.as_str()), ("Ann Martin", "Trains; Cie", "a\nb, c"));
        // One corrected keeps its kind
        assert_eq!(values(&c.emails), [("home", "ann@x.net"), ("Club", "new@x.org")]);
        assert_eq!(values(&c.phones), [("cell", "+33 7 00"), ("work", "01 23")]);
        for kept in ["N:Martin;Ann;Mary;Dr;", ";Atelier", "VALUE=uri:tel:+33 7 00", "X-OTHER:keep", "UID:u1"] { assert!(after.contains(kept), "{kept} in {after}"); }
        assert!(after.replace("\r\n ", "").contains("HHHHIIIIJJJJKKKK") && after.lines().all(|l| l.len() <= 76));
    }

    #[test]
    fn taken_away() {
        let after = edit(CARD, &Typed { emails: "ann@x.org".into(), ..Typed::default() });
        let c = card(&after);
        assert_eq!((c.name.as_str(), c.emails.len(), c.phones.len(), c.note.as_str()), ("ann@x.org", 1, 0, ""));
        assert!(!after.contains("X-ABLABEL") && !after.contains("NOTE") && after.contains("PHOTO"));
    }

    #[test]
    fn a_new_card() {
        let after = new("u2", &Typed { first: "Zoé".into(), emails: "z@x.org".into(), note: "é".repeat(60), ..Typed::default() });
        assert!(after.starts_with("BEGIN:VCARD\r\nVERSION:3.0\r\nUID:u2\r\nN:;Zoé;;;\r\n") && after.ends_with("\r\nEND:VCARD\r\n"));
        let c = card(&after);
        assert_eq!((c.name.as_str(), c.emails[0].value.as_str(), c.note.chars().count()), ("Zoé", "z@x.org", 60));
        // Nothing typed can make another property
        assert!(!new("u", &Typed { first: "a\r\nTEL:1".into(), ..Typed::default() }).contains("\r\nTEL"));
    }
}
