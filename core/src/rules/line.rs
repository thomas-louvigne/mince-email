//! A search of a rule as its form asks it: where to look, whether with `*` or with a regular
//! expression, and the text alone. What is more than that is written as a whole search.

use crate::i18n::Texts;
use crate::query::pattern::{bare, of_stars, to_stars, Pattern};
use crate::query::{judged_whole, single, Part, Verdict};

/// Where to look, by the key of its name.
pub const PLACES: [&str; 4] = ["filter_subject", "filter_from", "filter_to", WHOLE];
/// A whole search, with its filters.
pub const WHOLE: &str = "line_whole";
/// With `*`, or a regular expression.
pub const MODES: [&str; 2] = ["line_stars", "line_regex"];

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// One of `PLACES`.
    pub place: &'static str,
    pub regex: bool,
    pub text: String,
    /// The search as it was written: kept when nothing changes.
    pub was: String,
}

impl Default for Line { fn default() -> Self { Self { place: PLACES[0], regex: false, text: String::new(), was: String::new() } } }

impl Line {
    pub fn read(search: &str) -> Self {
        let (place, regex, text) = match single(search) {
            Some((part, regex, text)) => (match part { Part::Subject => PLACES[0], Part::From => PLACES[1], Part::To => PLACES[2] }, regex, text),
            None => (WHOLE, false, search.to_string()),
        };
        Self { place, regex, text, was: search.into() }
    }

    fn is_empty(&self) -> bool { self.text.trim().is_empty() }

    /// The search it makes, empty for nothing; else the key of what is wrong, and a detail.
    pub fn search(&self, texts: &Texts) -> Result<String, (&'static str, String)> {
        let text = self.text.trim();
        if text.is_empty() { return Ok(String::new()); }
        let was = Self::read(&self.was);
        let search = if (was.place, was.regex, was.text.trim()) == (self.place, self.regex, text) { self.was.clone() }
            else if self.place == WHOLE { text.into() }
            else {
                let name = texts.get(&format!("{}_typed", self.place)).to_string();
                if self.regex {
                    Pattern::new(bare(text))?;
                    format!("{name}/{}/", slashes(bare(text)))
                } else if text.contains('"') { return Err(("line_quotes", String::new())); }
                else if text.starts_with('/') || text.contains(char::is_whitespace) { format!("{name}\"{text}\"") } else { format!("{name}{text}") }
            };
        match judged_whole(&search) { Some(Err(wrong)) if self.regex || self.place == WHOLE || !wrong.0.starts_with("regex") => Err(wrong), _ => Ok(search) }
    }

    /// What is said of it while it is typed.
    pub fn judged(&self, texts: &Texts) -> Option<Verdict> {
        if self.is_empty() { return None; }
        if self.place == WHOLE { return judged_whole(&self.text); }
        let (starts, ends) = (self.text.trim().starts_with('*'), self.text.trim().ends_with('*'));
        Some(self.search(texts).map(|_| match (starts, ends) {
            _ if self.regex => "regex_right",
            _ if of_stars(self.text.trim()).is_none() => "stars_none",
            (false, true) => "stars_begins", (true, false) => "stars_ends", (true, true) => "stars_contains", (false, false) => "stars_whole",
        }))
    }

    /// The text once the mode is changed, the same search when it can be.
    pub fn turned(&self, regex: bool) -> String {
        let text = self.text.trim();
        if regex == self.regex || text.is_empty() { return self.text.clone(); }
        if regex { of_stars(text).unwrap_or_else(|| regex::escape(text)) } else { to_stars(bare(text)).unwrap_or_else(|| self.text.clone()) }
    }
}

/// The slashes inside an expression escaped: the first that is not would end it.
fn slashes(regex: &str) -> String {
    let mut escaped = false;
    regex.chars().flat_map(|c| {
        let add = c == '/' && !escaped;
        escaped = c == '\\' && !escaped;
        add.then_some('\\').into_iter().chain([c])
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(place: &'static str, regex: bool, text: &str) -> Line { Line { place, regex, text: text.into(), was: String::new() } }

    #[test]
    fn written_then_read() {
        let texts = Texts::built_in("fr");
        for (l, search) in [(line(PLACES[0], false, "[SPAM]*"), "objet:[SPAM]*"), (line(PLACES[0], false, "[SPAM] Gagné*"), "objet:\"[SPAM] Gagné*\""), (line(PLACES[0], true, r"^\[SPAM\]"), r"objet:/^\[SPAM\]/"),
            (line(PLACES[1], true, "a/ b"), r"de:/a\/ b/"), (line(PLACES[2], false, "/x"), "à:\"/x\""), (line(WHOLE, false, "de:a pj:oui"), "de:a pj:oui")] {
            assert_eq!(l.search(&texts), Ok(search.to_string()));
            assert_eq!(Line { was: String::new(), ..Line::read(search) }, l);
        }
        // Typed with its slashes, as it was seen elsewhere
        for typed in [r"/^\[SPAM\]/", r"/^\[SPAM\]\/"] { assert_eq!(line(PLACES[0], true, typed).search(&texts).unwrap(), r"objet:/^\[SPAM\]/"); }
        // What does not change stays as it was written
        for was in ["subject:x", "from:\"a b\"", "-objet:x", "objet: x", "x"] { assert_eq!(Line::read(was).search(&texts).unwrap(), was); }
        assert_eq!(line(PLACES[0], true, " ").search(&texts).unwrap(), "");
    }

    #[test]
    fn told_while_typed() {
        let texts = Texts::built_in("en");
        let said = |l: Line| l.judged(&texts).map(|v| v.map_err(|(key, _)| key));
        for (text, key) in [("a", "stars_none"), ("a*", "stars_begins"), ("*a", "stars_ends"), ("*a*", "stars_contains"), ("a*b", "stars_whole"), (r"^\[a", "stars_none")] { assert_eq!(said(line(PLACES[0], false, text)), Some(Ok(key)), "{text}"); assert_ne!(texts.get(key), key); }
        assert_eq!((said(line(PLACES[0], true, "^a")), said(line(PLACES[0], true, "[")), said(line(PLACES[0], false, "a \"b"))), (Some(Ok("regex_right")), Some(Err("regex_wrong")), Some(Err("line_quotes"))));
        assert_eq!((said(line(WHOLE, false, "form:x")), said(line(PLACES[0], false, "***")), said(Line::default())), (Some(Err("error_rule_search")), Some(Err("error_rule_search")), None));
        for key in PLACES.into_iter().chain(MODES).chain(["line_quotes"]) { assert_ne!(texts.get(key), key); }
    }

    #[test]
    fn from_a_mode_to_the_other() {
        for (stars, regex) in [("[SPAM]*", r"^\[SPAM\]"), ("*@x.org", r"@x\.org$"), ("*a*b*", "a.*b"), ("a*b", "^a.*b$")] {
            assert_eq!((line(PLACES[0], false, stars).turned(true), line(PLACES[0], true, regex).turned(false)), (regex.to_string(), stars.to_string()));
        }
        assert_eq!((line(PLACES[0], false, "a.b").turned(true), line(PLACES[0], true, "a|b+").turned(false)), (r"a\.b".into(), "a|b+".into()));
    }
}
