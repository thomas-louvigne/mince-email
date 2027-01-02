//! Regular expressions in a search: `subject:/^\[SPAM\]/`. They read what the cache keeps of
//! each mail; the text of the mails is only in an index of words.

use crate::mail::{Address, Envelope};
use regex::{Regex, RegexBuilder};

/// What an expression is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part { From, To, Subject }

impl Part {
    /// The part the filter `name` is about.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name { "from" | "de" => Self::From, "to" | "a" | "pour" => Self::To, "subject" | "objet" | "sujet" => Self::Subject, _ => return None })
    }
}

/// Capitals make no difference.
#[derive(Debug, Clone)]
pub struct Pattern(Regex);

impl PartialEq for Pattern { fn eq(&self, other: &Self) -> bool { self.0.as_str() == other.0.as_str() } }

impl Pattern {
    /// The expression of `/…/`; else the key of what is wrong, and a detail.
    pub fn read(text: &str) -> Result<Self, (&'static str, String)> {
        let inside = text.strip_prefix('/').filter(|t| t.ends_with('/')).map(|_| bare(text)).filter(|t| !t.is_empty()).ok_or(("regex_unclosed", String::new()))?;
        Self::new(inside)
    }

    /// The expression of a text with `*` for anything.
    pub fn stars(text: &str) -> Option<Self> { Self::new(&of_stars(text)?).ok() }

    pub fn new(inside: &str) -> Result<Self, (&'static str, String)> {
        // The reason is on the last line, under a drawing of the place
        let why = |e: regex::Error| e.to_string().lines().last().unwrap_or_default().trim_start_matches("error: ").to_string();
        RegexBuilder::new(inside).case_insensitive(true).dot_matches_new_line(true).build().map(Self).map_err(|e| ("regex_wrong", why(e)))
    }

    /// A name and an address are read one after the other: both begin and end.
    pub fn finds(&self, part: Part, e: &Envelope) -> bool {
        let person = |a: &Address| self.0.is_match(&a.name) || self.0.is_match(&a.email);
        match part { Part::Subject => self.0.is_match(&e.subject), Part::From => person(&e.from), Part::To => e.to.iter().chain(&e.cc).any(person) }
    }
}

/// The expression `word` seems to be meant for, between its slashes.
pub fn meant(word: &str) -> Option<String> {
    (word.starts_with(['^', '/']) || word.contains('\\') || word.contains(".*")).then(|| format!("/{}/", bare(word)))
}

/// An expression without the slashes around it, when it was typed with them, the last one escaped or not.
pub fn bare(text: &str) -> &str {
    let Some(inside) = text.strip_prefix('/') else { return text };
    let inside = inside.strip_suffix('/').unwrap_or(inside);
    // A `\` alone at the end was for the slash
    let alone = inside.chars().rev().take_while(|c| *c == '\\').count() % 2 == 1;
    if alone { &inside[..inside.len() - 1] } else { inside }
}

/// The expression of a text with `*` for anything: `[SPAM]*` is what begins with `[SPAM]`.
pub fn of_stars(text: &str) -> Option<String> {
    if !text.contains('*') || text.chars().all(|c| c == '*') { return None; }
    let inside: Vec<String> = text.trim_matches('*').split('*').map(regex::escape).collect();
    Some(format!("{}{}{}", if text.starts_with('*') { "" } else { "^" }, inside.join(".*"), if text.ends_with('*') { "" } else { "$" }))
}

/// The text with `*` whose expression is `regex`, when it is a simple one.
pub fn to_stars(regex: &str) -> Option<String> {
    let (start, rest) = match regex.strip_prefix('^') { Some(r) => ("", r), None => ("*", regex) };
    let (rest, end) = match rest.strip_suffix('$') { Some(r) => (r, ""), None => (rest, "*") };
    let text = format!("{start}{}{end}", rest.replace(".*", "*").replace('\\', ""));
    (of_stars(&text).as_deref() == Some(regex)).then_some(text)
}

/// How long the expression at the start of `text` is, its slashes included: the last one ends a word.
pub fn closed(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if i == 0 { if c != '/' { return None; } continue; }
        if c == '/' && !escaped && text[i + 1..].chars().next().is_none_or(char::is_whitespace) { return Some(i + 1); }
        escaped = c == '\\' && !escaped;
    }
    None
}
