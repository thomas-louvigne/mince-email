//! What is typed to search the mails: words, and filters such as `from:paul`,
//! `pj:oui` or `date:2023-05`. The filters are known in English and in French,
//! whatever the language of the interface.

use crate::mail::{join_addresses, Envelope};
use crate::names::fold;
use chrono::{Local, NaiveDate, TimeZone};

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
}

impl Query {
    pub fn parse(text: &str) -> Self {
        let mut q = Self::default();
        let mut pieces = pieces(text).into_iter();
        while let Some((name, value)) = pieces.next() {
            let Some(name) = name else { q.words.push(value); continue };
            // `from: paul`, with a space
            let value = if value.is_empty() { pieces.next().map(|(_, v)| v).unwrap_or_default() } else { value };
            if value.is_empty() { continue; }
            if !q.filter(&fold(&name), &value) { q.words.push(format!("{name}:{value}")); }
        }
        q
    }

    /// The filter `name` added; false when there is none such.
    fn filter(&mut self, name: &str, value: &str) -> bool {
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
    }

    /// Nothing is looked for.
    pub fn is_empty(&self) -> bool { *self == Self::default() }
}

/// The words and the `name:value` of `text`; quotes hold several words together.
fn pieces(text: &str) -> Vec<(Option<String>, String)> {
    let mut all = vec![];
    let (mut name, mut word, mut quoted, mut quotes) = (None, String::new(), false, false);
    for c in text.chars().chain([' ']) {
        match c {
            '"' => { quoted = !quoted; quotes = true; }
            ':' if !quotes && name.is_none() && !word.is_empty() => name = Some(std::mem::take(&mut word)),
            c if c.is_whitespace() && !quoted => {
                if name.is_some() || !word.is_empty() { all.push((name.take(), std::mem::take(&mut word))); }
                quotes = false;
            }
            c => word.push(c),
        }
    }
    // A quote never closed
    if name.is_some() || !word.trim().is_empty() { all.push((name, word.trim().into())); }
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
