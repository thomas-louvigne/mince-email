//! The addresses of a card and its birthday, changed without losing what is not shown of them.

use super::{escape, insert, parts, set, unescape, Line};
use crate::contact::{birthday, Place};

/// Where each part of a place is in the property: before them, the post office box and the rest of the street.
const AT: [usize; 5] = [2, 5, 3, 4, 6];

pub(super) fn read(line: &Line) -> Place {
    let all = parts(&line.value);
    let mut place = Place::default();
    for (p, at) in place.parts_mut().into_iter().zip(AT) {
        // On one line, as it is typed
        *p = all.get(at).map(|v| unescape(v).split('\n').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    }
    place
}

/// The addresses typed, in the order of those of the card: only the parts that differ are written.
/// One emptied is taken away with its name, one more is added.
pub(super) fn edit(all: &mut Vec<Line>, typed: &[Place]) {
    let mut gone = vec![];
    let mut new = typed.iter();
    for l in all.iter_mut().filter(|l| l.name == "ADR") {
        let (was, now) = (read(l), new.next().cloned().unwrap_or_default());
        if now == was { continue; }
        if now.is_empty() { gone.push(l.group.clone()); l.name.clear(); continue; }
        let mut values = parts(&l.value);
        values.resize(values.len().max(7), String::new());
        for ((n, w), at) in now.parts().into_iter().zip(was.parts()).zip(AT) { if n != w { values[at] = escape(n); } }
        l.value = values.join(";");
    }
    super::forget(all, &gone);
    for p in new.filter(|p| !p.is_empty()) {
        let mut values = vec![String::new(); 7];
        for (v, at) in p.parts().into_iter().zip(AT) { values[at] = escape(v); }
        insert(all, Line::new("ADR", values.join(";")));
    }
}

/// The birthday as it is shown; as the card has it when it is not understood.
pub(super) fn born(line: &Line) -> String {
    let Some(day) = birthday::read(&line.value) else { return line.shown() };
    // Apple writes a year that says there is none
    if line.params.to_ascii_uppercase().contains("X-APPLE-OMIT-YEAR") && let Some(rest) = day.strip_prefix("1604") { return format!("-{rest}"); }
    day
}

pub(super) fn set_born(all: &mut Vec<Line>, typed: &str) {
    let day = birthday::read(typed).unwrap_or_default();
    let dense = all.iter().any(|l| l.name == "VERSION" && l.value.trim() == "4.0");
    let day = match (dense, day.strip_prefix("--")) { (false, _) => day, (true, Some(rest)) => format!("--{}", rest.replace('-', "")), (true, None) => day.replace('-', "") };
    for l in all.iter_mut().filter(|l| l.name == "BDAY") { l.params.clear(); }
    set(all, "BDAY", day);
}

#[cfg(test)]
mod tests {
    use super::super::{edit, lines, read};
    use crate::contact::{Contact, ContactId, Place, Typed};

    const CARD: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ann\r\nN:;Ann;;;\r\nitem1.ADR;TYPE=home:BP 1;;1 rue\\nHaute;Lyon;;69001;France\r\nitem1.X-ABLabel:Club\r\nADR:;;2 rue Basse;Paris;;;\r\nEND:VCARD\r\n";

    fn card(c: &str) -> Contact { read(ContactId::default(), c).unwrap() }
    fn typed(c: &str) -> Typed { Typed::of(&card(c)) }

    #[test]
    fn an_address_changed() {
        let mut t = typed(CARD);
        assert_eq!(t.places[0], Place { street: "1 rue, Haute".into(), code: "69001".into(), city: "Lyon".into(), region: String::new(), country: "France".into() });
        assert_eq!(lines(&edit(CARD, &t)), lines(CARD));
        t.places[0].city = "Villeurbanne; est".into();
        t.places.push(Place { street: "3 quai".into(), ..Place::default() });
        t.places.push(Place { city: "  ".into(), ..Place::default() });
        let after = edit(CARD, &t);
        // The box, the lines of the street and the name stay
        for kept in ["item1.ADR;TYPE=home:BP 1;;1 rue\\nHaute;Villeurbanne\\; est;;69001;France", "item1.X-ABLABEL:Club", "ADR:;;2 rue Basse;Paris;;;\r\n", "ADR:;;3 quai;;;;\r\n"] { assert!(after.replace("\r\n ", "").contains(kept), "{kept} in {after}"); }
        assert_eq!(card(&after).places.len(), 3);
    }

    #[test]
    fn an_address_emptied() {
        let mut t = typed(CARD);
        t.places[0] = Place::default();
        let after = edit(CARD, &t);
        assert!(!after.contains("Lyon") && !after.contains("ABLABEL") && after.contains("Paris"));
    }

    #[test]
    fn a_birthday_changed() {
        let with = |line: &str| CARD.replace("FN:Ann", &format!("FN:Ann\r\n{line}"));
        assert_eq!([with("BDAY:19800203"), with("BDAY;X-APPLE-OMIT-YEAR=1604:1604-02-03"), with("BDAY;VALUE=text:circa 1800"), CARD.into()].map(|c| card(&c).birthday), ["1980-02-03", "--02-03", "circa 1800", ""]);
        // What is not understood stays, unless it is changed
        assert_eq!(lines(&edit(&with("BDAY;VALUE=text:circa 1800"), &typed(&with("BDAY;VALUE=text:circa 1800")))), lines(&with("BDAY;VALUE=text:circa 1800")));
        let put = |c: &str, day: &str| edit(c, &Typed { birthday: day.into(), ..typed(c) });
        assert!(put(CARD, "19800203").contains("\r\nBDAY:1980-02-03\r\n") && put(&CARD.replace("3.0", "4.0"), "--02-03").contains("\r\nBDAY:--0203\r\n"));
        assert!(put(&with("BDAY;X-APPLE-OMIT-YEAR=1604:1604-02-03"), "1980-02-04").contains("\r\nBDAY:1980-02-04\r\n") && !put(&with("BDAY:19800203"), "").contains("BDAY"));
    }

    #[test]
    fn the_other_fields() {
        let c = CARD.replace("FN:Ann", "FN:Ann\r\nNICKNAME:Nan\r\nTITLE:Chef\\, atelier\r\nURL;TYPE=HOME:https://a.org/x\\,y");
        let t = typed(&c);
        assert_eq!((t.nickname.as_str(), t.job.as_str(), t.websites.as_str()), ("Nan", "Chef, atelier", "https://a.org/x,y"));
        assert_eq!(lines(&edit(&c, &t)), lines(&c));
        let after = edit(&c, &Typed { nickname: String::new(), job: "Cheffe".into(), websites: "https://b.org, c.org".into(), ..t });
        assert!(!after.contains("NICKNAME") && after.contains("\r\nTITLE:Cheffe\r\n") && after.contains("URL;TYPE=HOME:https://b.org\r\n") && after.contains("\r\nURL:c.org\r\n"));
    }
}
