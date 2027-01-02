//! What is typed to search the mails: words, and filters such as `from:paul`,
//! `pj:oui` or `date:2023-05`; a `-` before one takes away what it finds. The filters are known in English and in French,
//! whatever the language of the interface. Between slashes, `subject:/^\[SPAM\]/`, a regular expression.

use crate::mail::{join_addresses, Envelope};
use crate::names::fold;
use chrono::{Local, NaiveDate, TimeZone};

mod filters;
pub mod pattern;

pub use filters::{has, toggled, FILTERS};
pub use pattern::Part;
use pattern::{closed, Pattern};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// Found anywhere: in the people, the subject or the text.
    pub words: Vec<String>,
    pub from: Vec<String>,
    /// Among those it is written to, copies included.
    pub to: Vec<String>,
    pub subject: Vec<String>,
    /// Its folder, or one of its tags.
    pub within: Vec<String>,
    pub account: Vec<String>,
    pub attachments: Option<bool>,
    pub read: Option<bool>,
    pub starred: Option<bool>,
    /// From this second on, and before this one.
    pub since: Option<i64>,
    pub until: Option<i64>,
    /// Regular expressions, each for a part of the mail.
    pub like: Vec<(Part, Pattern)>,
    /// What the mails must not be, one thing in each.
    pub not: Vec<Query>,
}

impl Query {
    pub fn parse(text: &str) -> Self { Self::read(text).0 }

    /// The same for the rules, where a mistake would sort the wrong mails: what is not
    /// understood is an error, which gives it.
    pub fn strict(text: &str) -> Result<Self, String> {
        let (q, wrong) = Self::read(text);
        let said = |q: &Self| q.words.iter().chain(&q.subject).all(|w| w.contains(char::is_alphanumeric));
        match wrong {
            Some(w) => Err(w),
            None if q.is_empty() || !said(&q) || !q.not.iter().all(said) => Err(format!("\"{text}\"")),
            None => Ok(q),
        }
    }

    /// What `text` asks, and the first of its filters that is none.
    fn read(text: &str) -> (Self, Option<String>) {
        let (mut q, mut wrong) = (Self::default(), None);
        let mut pieces = pieces(text).into_iter().peekable();
        while let Some(Piece { not, name, value, pattern, quoted }) = pieces.next() {
            let mut one = Self::default();
            let to = if not { &mut one } else { &mut q };
            if let (Some(name), true) = (&name, pattern) {
                // One not finished, or wrong, looks for nothing
                match Part::named(&fold(name)).zip(Pattern::read(&value).ok()) { Some(like) => to.like.push(like), None => { wrong.get_or_insert(format!("{name}:{value}")); } }
            } else if let Some(name) = name {
                // `from: paul`, with a space
                let value = if value.is_empty() { pieces.next_if(|p| p.name.is_none()).map(|p| p.value).unwrap_or_default() } else { value };
                let known = !value.is_empty() && to.filter(&fold(&name), &value);
                if !known { wrong.get_or_insert(format!("{name}:{value}")); }
                if !known && !value.is_empty() { to.words.push(format!("{name}:{value}")); }
            } else {
                // Of what? A rule would take it for a word
                if pattern { wrong.get_or_insert(value.clone()); }
                // `[SPAM]*`: the subjects that begin so
                let stars = Some(&value).filter(|v| !quoted && (v.starts_with('*') || v.ends_with('*'))).and_then(|v| Pattern::stars(v));
                match stars { Some(p) => to.like.push((Part::Subject, p)), None => to.words.push(value) }
            }
            if !one.is_empty() { q.not.push(one); }
        }
        (q, wrong)
    }

    /// The filter `name` added; false when there is none such.
    fn filter(&mut self, name: &str, value: &str) -> bool {
        if let Some(like) = Part::named(name).zip(Pattern::stars(value)) { self.like.push(like); return true; }
        match name {
            "from" | "de" => self.from.push(fold(value)),
            "to" | "a" | "pour" => self.to.push(fold(value)),
            "subject" | "objet" | "sujet" => self.subject.push(value.into()),
            "in" | "tag" | "dans" => self.within.push(fold(value)),
            "account" | "compte" => self.account.push(fold(value)),
            "attachment" | "attachments" | "pj" | "read" | "lu" | "starred" | "suivi" => {
                let Some(on) = yes(value) else { return false };
                *match name { "read" | "lu" => &mut self.read, "starred" | "suivi" => &mut self.starred, _ => &mut self.attachments } = Some(on);
            }
            "date" | "after" | "apres" | "before" | "avant" => {
                let Some((start, end)) = period(value) else { return false };
                if matches!(name, "date" | "after" | "apres") { self.since = Some(start); }
                if name == "date" { self.until = Some(end); }
                if matches!(name, "before" | "avant") { self.until = Some(start); }
            }
            _ => return false,
        }
        true
    }

    /// Whether the mail passes the filters (not the words nor the subject, which the
    /// index of the texts knows); `folder`: the name shown of its folder.
    pub fn fits(&self, e: &Envelope, folder: &str) -> bool {
        let holds = |wanted: &[String], text: &str| { let text = fold(text); wanted.iter().all(|w| text.contains(w)) };
        let is = |wanted: Option<bool>, on: bool| wanted.is_none_or(|w| w == on);
        is(self.attachments, e.has_attachments) && is(self.read, e.flags.seen) && is(self.starred, e.flags.starred)
            && self.since.is_none_or(|s| e.date >= s) && self.until.is_none_or(|u| e.date < u)
            && (self.account.is_empty() || holds(&self.account, &e.id.account))
            && (self.from.is_empty() || holds(&self.from, &e.from.to_string()))
            && (self.to.is_empty() || holds(&self.to, &format!("{} {}", join_addresses(&e.to), join_addresses(&e.cc))))
            && self.within.iter().all(|w| fold(folder).contains(w) || e.tags.iter().any(|t| fold(t).contains(w)))
            && self.like.iter().all(|(part, pattern)| pattern.finds(*part, e))
            && self.not.iter().all(|q| q.is_text() || !q.fits(e, folder))
    }

    /// Whether it asks for words or a subject, which the index of the texts knows.
    pub fn is_text(&self) -> bool { !self.words.is_empty() || !self.subject.is_empty() }

    /// Nothing is looked for.
    pub fn is_empty(&self) -> bool { *self == Self::default() }
}

/// The key of what is right; else of what is wrong, and a detail.
pub type Verdict = Result<&'static str, (&'static str, String)>;

/// Whether the regular expressions of `text` are right, if it has any: the first that is not, else.
pub fn judged(text: &str) -> Option<Verdict> {
    let all: Vec<Verdict> = pieces(text).into_iter().filter_map(|p| match (&p.name, p.pattern) {
        (Some(_), true) => Some(Pattern::read(&p.value).map(|_| "regex_right")),
        (None, true) => Some(Err(("regex_of_what", p.value))),
        (name, false) if !p.quoted && name.as_ref().is_none_or(|n| Part::named(&fold(n)).is_some()) => pattern::meant(&p.value).map(|better| Err(("regex_slashes", better))),
        _ => None,
    }).collect();
    (!all.is_empty()).then(|| all.into_iter().collect::<Result<Vec<_>, _>>().map(|_| "regex_right"))
}

/// The same for a search of a rule, where everything must be understood; nothing of an empty one.
pub fn judged_whole(text: &str) -> Option<Verdict> {
    if text.trim().is_empty() { return None; }
    judged(text).or_else(|| Some(Query::strict(text).map(|_| "search_right").map_err(|wrong| ("error_rule_search", wrong.trim_matches('"').into()))))
}

/// The one filter `text` is made of, when it is about a part of the mail: whether it is a regular
/// expression, and what it looks for.
pub fn single(text: &str) -> Option<(Part, bool, String)> {
    let mut all = pieces(text);
    let Piece { not: false, name: Some(name), value, pattern, .. } = all.pop().filter(|_| all.is_empty())? else { return None };
    Some((Part::named(&fold(&name))?, pattern, if pattern { pattern::bare(&value).replace("\\/", "/") } else { value }))
}

/// A word or a `name:value`, with a `-` before it or not; `pattern`: written between slashes.
struct Piece { not: bool, name: Option<String>, value: String, pattern: bool, quoted: bool }

/// The pieces of `text`; quotes hold several words together.
fn pieces(text: &str) -> Vec<Piece> {
    let mut all = vec![];
    let (mut not, mut name, mut word, mut quoted, mut quotes) = (false, None, String::new(), false, false);
    let mut after = 0;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if i < after { continue; }
        match c {
            // A pattern may hold spaces and quotes; it goes on until its last slash
            ':' if !quotes && Part::named(&fold(&word)).is_some() && text[i + 1..].starts_with('/') => {
                let value = &text[i + 1..][..closed(&text[i + 1..]).unwrap_or(text.len() - i - 1)];
                all.push(Piece { not, name: Some(std::mem::take(&mut word)), value: value.into(), pattern: true, quoted: false });
                (not, after) = (false, i + 1 + value.len());
            }
            '"' => { quoted = !quoted; quotes = true; }
            '-' if !not && !quotes && name.is_none() && word.is_empty() => not = true,
            ':' if !quotes && name.is_none() && !word.is_empty() => name = Some(std::mem::take(&mut word)),
            c if c.is_whitespace() && !quoted => {
                // Nothing after it: a dash
                if not && !quotes && name.is_none() && word.is_empty() { (not, word) = (false, "-".into()); }
                if name.is_some() || !word.is_empty() {
                    let pattern = name.is_none() && !quotes && closed(&word) == Some(word.len());
                    all.push(Piece { not, name: name.take(), value: std::mem::take(&mut word), pattern, quoted: quotes });
                }
                (not, quotes) = (false, false);
            }
            c => word.push(c),
        }
    }
    // A quote never closed
    if name.is_some() || !word.trim().is_empty() { all.push(Piece { not, name, value: word.trim().into(), pattern: false, quoted: true }); }
    all
}

fn yes(value: &str) -> Option<bool> {
    match fold(value).as_str() { "yes" | "oui" | "true" | "1" => Some(true), "no" | "non" | "false" | "0" => Some(false), _ => None }
}

/// The seconds a date starts and ends at: `2023`, `2023-05`, `2023-05-14`, `14/05/2023`.
fn period(value: &str) -> Option<(i64, i64)> {
    let mut n: Vec<i32> = value.split(['-', '/']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    if n.first()? < &1000 { n.reverse(); }
    let (year, month, day) = (n[0], n.get(1).copied(), n.get(2).copied());
    if n.len() > 3 || !(1000..=9998).contains(&year) { return None; }
    let start = NaiveDate::from_ymd_opt(year, month.unwrap_or(1).try_into().ok()?, day.unwrap_or(1).try_into().ok()?)?;
    let end = match (month, day) {
        (_, Some(_)) => start.succ_opt()?,
        (Some(_), None) => start.checked_add_months(chrono::Months::new(1))?,
        _ => start.checked_add_months(chrono::Months::new(12))?,
    };
    let at = |d: NaiveDate| Some(Local.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).earliest()?.timestamp());
    Some((at(start)?, at(end)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::Address;
    use crate::testing::envelope;

    #[test]
    fn words_and_filters() {
        let q = Query::parse("de:paul  \"two words\" à: \"Ann Lee\" objet:facture pj:oui lu:non dans:Travail reste");
        assert_eq!((q.from, q.to, q.subject), (vec!["paul".to_string()], vec!["ann lee".to_string()], vec!["facture".to_string()]));
        assert_eq!(q.words, ["two words", "reste"]);
        assert_eq!((q.attachments, q.read, q.starred, q.within), (Some(true), Some(false), None, vec!["travail".to_string()]));
        // What is no filter is searched as it is
        assert_eq!(Query::parse("http://x.org a:b:c pj:facture \"de:x\"").words, ["http://x.org", "pj:facture", "de:x"]);
        assert!(Query::parse("from:").is_empty() && Query::parse(" ").is_empty());
        assert_eq!(Query::parse("\"never closed").words, ["never closed"]);
    }

    #[test]
    fn what_must_not_be() {
        let q = Query::parse("lunch -de:paul -\"two words\" -objet:x - a-b");
        assert_eq!((q.words.as_slice(), q.not.len()), (["lunch".to_string(), "-".into(), "a-b".into()].as_slice(), 3));
        assert_eq!((&q.not[0].from, &q.not[1].words, &q.not[2].subject), (&vec!["paul".to_string()], &vec!["two words".to_string()], &vec!["x".to_string()]));
        // The words are for the index of the texts
        assert!(q.fits(&envelope(1), "INBOX") && !Query::parse("-de:ann").fits(&envelope(1), "INBOX"));
        assert!(!Query::parse("-date:2026").fits(&envelope(1), "INBOX") && Query::parse("-date:2025").fits(&envelope(1), "INBOX"));
    }

    #[test]
    fn mistakes_are_told_to_the_rules() {
        for good in ["de:paul", "-pj:oui", "facture", "de: paul", "\"http://x.org\""] { assert_eq!(Query::strict(good), Ok(Query::parse(good)), "{good}"); }
        for (wrong, told) in [("-form:paul", "form:paul"), ("pj:facture", "pj:facture"), ("de:", "de:"), ("de: objet:x", "de:"), ("", "\"\""), ("-!!", "\"-!!\""), ("objet:?", "\"objet:?\"")] {
            assert_eq!(Query::strict(wrong), Err(told.to_string()), "{wrong}");
        }
    }

    #[test]
    fn regular_expressions() {
        let mut e = Envelope { subject: "[SPAM] Win: a \"big\" prize".into(), from: Address::new("Élodie", "e@shop.org"), ..envelope(1) };
        let fits = |e: &Envelope, text: &str| { let q = Query::strict(text).unwrap(); q.fits(e, "INBOX") };
        for yes in ["objet:/^\\[SPAM\\]/", "subject:/^\\[spam\\] win: a \"big/", "de:/@shop\\.(com|org)$/ pj:non", "de:/^élodie$/", "à:/^me@/", "-objet:/^win/", "sujet:/z/ lu:non"] { assert!(fits(&e, yes), "{yes}"); }
        for no in ["objet:/^win/", "-objet:/^\\[SPAM\\]/", "de:/shop$/", "objet:/spam/ lu:oui"] { assert!(!fits(&e, no), "{no}"); }
        e.subject = "Re: [SPAM]".into();
        assert!(!fits(&e, "objet:/^\\[SPAM\\]/"));
        // A slash inside is escaped, or not at the end of a word
        e.subject = "a/b c/ d".into();
        assert!(fits(&e, "objet:/^a/b/") && fits(&e, "objet:/b c\\/ d$/"));
        // With `*`, as everyone writes it
        e.subject = "[SPAM] Win a prize".into();
        for yes in ["[SPAM]*", "*prize", "objet:\"[spam] win*\"", "objet:[spam]*prize", "de:*@shop.org", "de:élo*", r"objet:/^\[SPAM\]\/"] { assert!(fits(&e, yes), "{yes}"); }
        for no in ["Win*", "objet:win*", "objet:*win", "de:*@shop.com", "-[SPAM]*"] { assert!(!fits(&e, no), "{no}"); }
        assert_eq!((Query::parse("* **").words.len(), Query::parse("2*3").words.len()), (2, 1));
        // Of nothing, wrong or not finished: told to the rules, and not searched meanwhile
        for wrong in ["/^\\[SPAM\\]/", "objet:/[/", "objet:/^a b", "objet:/", "objet://"] { assert!(Query::strict(wrong).is_err(), "{wrong}"); }
        for waits in ["objet:/^\\[SP", "objet:/[/", "de:/"] { assert!(Query::parse(waits).is_empty(), "{waits}"); }
        let told = |text: &str| judged(text).map(|j| j.map_err(|(key, _)| key));
        for (text, said) in [("objet:/^\\[SPAM\\]/ pj:oui", Some(Ok("regex_right"))), ("de:paul", None), ("\"^a\" [a] tag:^a", None), ("objet:^a", Some(Err("regex_slashes"))), ("objet:/a/ de:/[/", Some(Err("regex_wrong"))), ("objet:/^a", Some(Err("regex_unclosed"))), ("/^a/", Some(Err("regex_of_what")))] {
            assert_eq!(told(text), said, "{text}");
            if let Some(Err(key)) = said { assert_ne!(crate::i18n::Texts::default().get(key), key); }
        }
        for (text, better) in [(r"/^\[SPAM\]\/", r"/^\[SPAM\]/"), (r"objet:^\[SPAM\]", r"/^\[SPAM\]/"), ("/^a", "/^a/"), (".*spam.*", "/.*spam.*/")] { assert_eq!(judged(text), Some(Err(("regex_slashes", better.into()))), "{text}"); }
        assert_eq!((judged_whole(" "), judged_whole("de:paul x"), judged_whole("form:x")), (None, Some(Ok("search_right")), Some(Err(("error_rule_search", "form:x".into())))));
        for key in ["regex_right", "regex_slashes", "search_right"] { assert_ne!(crate::i18n::Texts::default().get(key), key); }
        assert_eq!(judged("objet:/[/"), Some(Err(("regex_wrong", "unclosed character class".into()))));
        // In quotes, and for the other filters, slashes are slashes
        assert_eq!((Query::parse("objet:\"/etc/\"").subject, Query::parse("tag:/a/").within), (vec!["/etc/".to_string()], vec!["/a/".to_string()]));
        assert!(Query::strict("\"/etc/\"").is_ok());
    }

    #[test]
    fn dates() {
        let span = |text: &str| { let q = Query::parse(text); (q.since, q.until) };
        let day = 24 * 3600;
        let (start, end) = span("date:2023-02-14");
        assert_eq!(end.unwrap() - start.unwrap(), day);
        assert_eq!(span("date:14/02/2023"), (start, end));
        let (from, to) = span("date:2023-02");
        assert_eq!((to.unwrap() - from.unwrap()) / day, 28);
        assert_eq!(span("après:2023-02-14 avant:2023-02-15"), (start, end));
        for wrong in ["date:soon", "date:2023-13", "date:99999", "date:2023-1-1-1", "date:"] { assert_eq!(span(wrong), (None, None), "{wrong}"); }
    }

    #[test]
    fn mails_that_fit() {
        let mut e = Envelope { from: Address::new("Élodie", "e@x.org"), tags: vec!["Clients/Été".into()], has_attachments: true, ..envelope(1) };
        let fits = |e: &Envelope, text: &str| Query::parse(text).fits(e, "INBOX");
        for yes in ["de:elodie", "de:x.org", "to:me@example", "pj:oui", "lu:non", "tag:ete", "dans:inbox", "compte:work", "after:2020", "words"] { assert!(fits(&e, yes), "{yes}"); }
        for no in ["de:paul", "to:elodie", "pj:non", "read:yes", "tag:autre", "compte:home", "before:2020", "starred:yes"] { assert!(!fits(&e, no), "{no}"); }
        e.flags.seen = true;
        assert!(fits(&e, "read:yes"));
    }
}
