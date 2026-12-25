//! The contacts of a CSV file made cards: those of Google (its columns of now and of
//! before 2024), of Outlook, and simple tables. What has no place in a card goes to its note.

use super::{escape, written, Line};
use crate::csv::rows;

/// What Google writes between several values of a cell.
const SEVERAL: &str = ":::";
/// The group Google puts every contact in: it tells nothing.
const EVERYONE: &str = "myContacts";
/// How many addresses, phones… of a contact are looked for.
const MANY: usize = 20;

/// The columns of one value, in the languages of the programs that write them.
const FIRST: &[&str] = &["first name", "given name", "prénom", "prenom"];
const MIDDLE: &[&str] = &["middle name", "additional name", "deuxième prénom"];
const LAST: &[&str] = &["last name", "family name", "surname", "nom de famille", "nom"];
const PREFIX: &[&str] = &["name prefix", "title", "titre"];
const SUFFIX: &[&str] = &["name suffix", "suffix", "suffixe"];
const FULL: &[&str] = &["name", "full name", "display name", "nom complet", "nom affiché", "file as"];
const NICKNAME: &[&str] = &["nickname", "surnom"];
const ORGANIZATION: &[&str] = &["organization name", "organization 1 - name", "company", "organization", "organisation", "société", "entreprise"];
const DEPARTMENT: &[&str] = &["organization department", "organization 1 - department", "department", "service"];
const JOB: &[&str] = &["organization title", "organization 1 - title", "job title", "fonction"];
const BIRTHDAY: &[&str] = &["birthday", "date de naissance", "anniversaire"];
const NOTE: &[&str] = &["notes", "note", "remarques"];
const LABELS: &[&str] = &["labels", "group membership"];
const CATEGORIES: &[&str] = &["categories", "catégories", "libellés", "groupes", "groups"];
const EMAILS: &[&str] = &["e-mail address", "e-mail 2 address", "e-mail 3 address", "e-mail", "email", "email address", "mail", "primary email", "secondary email", "adresse de messagerie", "adresse e-mail", "courriel"];
/// With what each phone is.
const PHONES: &[(&str, &str)] = &[("mobile phone", "mobile"), ("mobile number", "mobile"), ("mobile", "mobile"), ("téléphone mobile", "mobile"), ("portable", "mobile"), ("primary phone", ""), ("phone", ""), ("phone number", ""), ("téléphone", ""),
    ("home phone", "home"), ("home phone 2", "home"), ("tél. domicile", "home"), ("téléphone (domicile)", "home"), ("business phone", "work"), ("business phone 2", "work"), ("work phone", "work"), ("tél. bureau", "work"), ("téléphone (bureau)", "work"),
    ("other phone", ""), ("home fax", "home fax"), ("business fax", "work fax"), ("fax number", "fax"), ("pager", "pager")];
const PAGES: &[&str] = &["web page", "website", "site web", "personal web page"];
/// What Outlook says of itself, not of the contact.
const NOTHING: &[&str] = &["e-mail type", "e-mail 2 type", "e-mail 3 type", "e-mail display name", "e-mail 2 display name", "e-mail 3 display name", "initials", "priority", "private", "sensitivity", "gender"];

/// A row, with the names of its columns; a cell taken is emptied.
struct Row { cells: Vec<(String, String)>, names: Vec<String> }

impl Row {
    fn take(&mut self, columns: &[&str]) -> String {
        for c in columns {
            if let Some((_, v)) = self.cells.iter_mut().find(|(n, v)| n == c && !v.is_empty()) { return std::mem::take(v); }
        }
        String::new()
    }

    /// The columns `E-mail 1 - Value` and its label, and those that follow; each value apart.
    fn numbered(&mut self, what: &str) -> Vec<(String, String)> {
        let mut all = vec![];
        for n in 1..=MANY {
            let (label, values) = (self.take(&[&format!("{what} {n} - label"), &format!("{what} {n} - type")]), self.take(&[&format!("{what} {n} - value")]));
            all.extend(pieces(&values).into_iter().map(|v| (label.trim_start_matches('*').trim().to_string(), v)));
        }
        all
    }
}

fn pieces(cell: &str) -> Vec<String> { cell.split(SEVERAL).map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect() }

/// A contact of the file, without the name a card has on the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Found { name: String, lines: Vec<Line> }

impl Found {
    pub fn name(&self) -> &str { &self.name }

    pub fn card(&self, uid: &str) -> String {
        let line = |name: &str, value: &str| Line::new(name, value.into());
        let all: Vec<Line> = [line("BEGIN", "VCARD"), line("VERSION", "3.0"), line("UID", uid)].into_iter().chain(self.lines.iter().cloned()).chain([line("END", "VCARD")]).collect();
        written(&all)
    }
}

/// The contacts of a file, and how many of its rows have none; the key of what is wrong with it.
pub fn read(text: &str) -> Result<(Vec<Found>, usize), &'static str> {
    let mut all = rows(text).into_iter();
    let names: Vec<String> = all.next().unwrap_or_default().iter().map(|n| n.trim().to_string()).collect();
    let rows: Vec<Vec<String>> = all.collect();
    let count = rows.len();
    let found: Vec<Found> = rows.into_iter().filter_map(|r| {
        let cells = names.iter().map(|n| n.to_lowercase()).zip(r.into_iter().map(|c| c.trim().replace('\r', ""))).collect();
        contact(Row { cells, names: names.clone() })
    }).collect();
    if found.is_empty() { return Err("error_csv_unknown"); }
    let without = count - found.len();
    Ok((found, without))
}

/// The lines of a card being made.
#[derive(Default)]
struct Card { lines: Vec<Line>, groups: usize }

impl Card {
    fn text(&mut self, name: &str, value: &str) { if !value.is_empty() { self.lines.push(Line::new(name, escape(value))); } }

    /// A property as it is written, with what it is: a type the cards know, else a name of its own.
    fn labeled(&mut self, name: &str, label: &str, value: String) {
        let types = match label.to_lowercase().as_str() {
            "home" | "domicile" | "personnel" => "TYPE=HOME", "work" | "bureau" | "travail" | "professionnel" => "TYPE=WORK",
            "mobile" | "cell" | "portable" => "TYPE=CELL", "fax" => "TYPE=FAX", "home fax" => "TYPE=HOME,FAX", "work fax" => "TYPE=WORK,FAX", "pager" => "TYPE=PAGER",
            "" | "other" | "autre" => "",
            _ => {
                self.groups += 1;
                let group = format!("item{}", self.groups);
                self.lines.push(Line { group: group.clone(), ..Line::new(name, value) });
                self.lines.push(Line { group, ..Line::new("X-ABLABEL", escape(label)) });
                return;
            }
        };
        self.lines.push(Line { params: types.into(), ..Line::new(name, value) });
    }
}

/// Whether the cards can hold this date: `1980-02-03`, or `--02-03` without its year.
fn is_date(text: &str) -> bool {
    let shape: String = text.chars().map(|c| if c.is_ascii_digit() { '9' } else { c }).collect();
    ["9999-99-99", "--99-99"].contains(&shape.as_str())
}

/// The post office box, the rest of the street, the street, the city, the region, the code and the country.
fn address(parts: &[String; 7], whole: &str) -> Option<String> {
    let words = |t: &str| t.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
    let known = words(&parts.join(" "));
    // Google keeps in the whole what it could not cut
    if words(whole).iter().any(|w| !known.contains(w)) { return Some(format!(";;{};;;;", escape(whole))); }
    (!known.is_empty()).then(|| parts.iter().map(|p| escape(p)).collect::<Vec<_>>().join(";"))
}

fn contact(mut r: Row) -> Option<Found> {
    let mut card = Card::default();
    let whole = r.take(FULL);
    let [first, middle, mut last, prefix, suffix] = [FIRST, MIDDLE, LAST, PREFIX, SUFFIX].map(|c| r.take(c));
    let (nickname, organization, department, job) = (r.take(NICKNAME), r.take(ORGANIZATION), r.take(DEPARTMENT), r.take(JOB));
    if [&first, &middle, &last].iter().all(|n| n.is_empty()) { last.clone_from(&whole); }
    let mut emails: Vec<(String, String)> = r.numbered("e-mail");
    for c in EMAILS { emails.extend(pieces(&r.take(&[c])).into_iter().map(|e| (String::new(), e))); }
    let mut phones = r.numbered("phone");
    for (c, kind) in PHONES { phones.extend(pieces(&r.take(&[c])).into_iter().map(|p| (kind.to_string(), p))); }

    let full = [&prefix, &first, &middle, &last, &suffix].into_iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    let values = |all: &[(String, String)]| all.first().map(|(_, v)| v.clone()).unwrap_or_default();
    let name = [whole, full, organization.clone(), nickname.clone(), values(&emails), values(&phones)].into_iter().find(|n| !n.is_empty())?;
    card.lines.push(Line::new("N", [&last, &first, &middle, &prefix, &suffix].map(|p| escape(p)).join(";")));
    card.text("FN", &name);
    card.text("NICKNAME", &nickname);
    let place = if department.is_empty() { escape(&organization) } else { format!("{};{}", escape(&organization), escape(&department)) };
    if !place.is_empty() { card.lines.push(Line::new("ORG", place)); }
    card.text("TITLE", &job);
    for (label, e) in emails { card.labeled("EMAIL", &label, escape(&e)); }
    for (label, p) in phones { card.labeled("TEL", &label, escape(&p)); }
    addresses(&mut r, &mut card);
    let mut pages = r.numbered("website");
    for c in PAGES { pages.extend(pieces(&r.take(&[c])).into_iter().map(|p| (String::new(), p))); }
    for (label, page) in pages { card.labeled("URL", &label, escape(&page)); }
    let photo = r.take(&["photo"]);
    if photo.starts_with("https://") && !photo.contains(char::is_whitespace) { card.lines.push(Line { params: "VALUE=uri".into(), ..Line::new("PHOTO", photo) }); }

    let mut notes = vec![r.take(NOTE)];
    let birthday = r.take(BIRTHDAY);
    // Any other date is said as it was written: 1/2 is not the same day everywhere
    if is_date(&birthday) { card.lines.push(Line::new("BDAY", birthday)); } else if !birthday.is_empty() && !birthday.starts_with("0/0") { notes.push(format!("Birthday: {birthday}")); }
    let mut labels = pieces(&r.take(LABELS));
    labels.extend(r.take(CATEGORIES).split([';', ',']).map(|l| l.trim().to_string()));
    let mut kept: Vec<String> = vec![];
    for l in labels.iter().map(|l| l.trim_start_matches('*').trim()).filter(|l| !l.is_empty() && *l != EVERYONE) { let l = escape(l); if !kept.contains(&l) { kept.push(l); } }
    if !kept.is_empty() { card.lines.push(Line::new("CATEGORIES", kept.join(","))); }

    for what in ["relation", "event", "custom field"] { notes.extend(r.numbered(what).into_iter().map(|(label, v)| if label.is_empty() { v } else { format!("{label}: {v}") })); }
    for c in NOTHING { r.take(&[c]); }
    // Nothing of the file is lost
    notes.extend(r.cells.iter().zip(&r.names).filter(|((_, v), _)| !v.is_empty()).map(|((_, v), name)| format!("{name}: {v}")));
    notes.retain(|n| !n.is_empty());
    card.text("NOTE", &notes.join("\n"));
    Some(Found { name, lines: card.lines })
}

fn addresses(r: &mut Row, card: &mut Card) {
    for n in 1..=MANY {
        let mut of = |part: &str| r.take(&[&format!("address {n} - {part}")]);
        let (label, kind, whole) = (of("label"), of("type"), of("formatted"));
        let parts = ["po box", "extended address", "street", "city", "region", "postal code", "country"].map(of);
        if let Some(a) = address(&parts, &whole) { card.labeled("ADR", if label.is_empty() { &kind } else { &label }.trim_start_matches('*').trim(), a); }
    }
    for (what, kind) in [("home", "home"), ("business", "work"), ("other", "")] {
        let mut of = |part: &str| r.take(&[&format!("{what} {part}")]);
        let street = [of("street"), of("street 2"), of("street 3")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
        let (country, other) = (of("country/region"), of("country"));
        let parts = [of("address po box"), String::new(), street, of("city"), of("state"), of("postal code"), if country.is_empty() { other } else { country }];
        if let Some(a) = address(&parts, "") { card.labeled("ADR", kind, a); }
    }
    let simple = r.take(&["address", "adresse"]);
    if let Some(a) = address(&Default::default(), &simple) { card.labeled("ADR", "", a); }
}

#[cfg(test)]
mod tests;
