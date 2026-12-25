//! A mail being written: a new one, an answer, a forward; what must be right
//! before it is sent; its text as sent.

use crate::mail::{join_addresses, parse_addresses, Address, Mail};
use crate::names::fold;
use crate::Format;
use serde::{Deserialize, Serialize};

/// A mail being written. The addresses are as typed, checked by `check`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    /// The account it is sent from.
    pub account: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    /// The messages it answers, the oldest first.
    pub references: Vec<String>,
    /// The files joined, by their paths.
    pub attachments: Vec<String>,
    pub format: Format,
    /// Sent as HTML with the text, else the text alone.
    pub html: bool,
    pub body: String,
}

/// Why a mail can't be sent as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NoRecipient,
    BadAddress(String),
}

/// The recipients of a draft, read.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipients { pub to: Vec<Address>, pub cc: Vec<Address>, pub bcc: Vec<Address> }

/// What a new mail starts with.
#[derive(Debug, Clone, Copy, Default)]
pub struct Start<'a> {
    pub account: &'a str,
    pub format: Format,
    pub html: bool,
    pub signature: &'a str,
}

/// The line over a quoted mail, in the language of the interface: `{date}` and `{from}` replaced.
pub struct Quoted<'a> { pub intro: &'a str, pub date: &'a str }

impl Draft {
    pub fn new(start: Start) -> Self {
        Self {
            account: start.account.into(), format: start.format, html: start.html,
            body: if start.signature.trim().is_empty() { String::new() } else { format!("\n\n{}\n", crate::signature::block(start.signature)) },
            ..Self::default()
        }
    }

    /// An answer to `mail`, to everyone with `all`; `mine`: the user's own addresses.
    pub fn reply(start: Start, mail: &Mail, all: bool, mine: &[String], quoted: &Quoted) -> Self {
        let e = &mail.envelope;
        let is_mine = |a: &Address| mine.iter().any(|m| a.same(m));
        // Answering one's own mail goes on with the same people
        let to: Vec<Address> = if !e.reply_to.is_empty() { e.reply_to.clone() } else if is_mine(&e.from) { e.to.clone() } else { vec![e.from.clone()] };
        let mut cc: Vec<Address> = vec![];
        if all {
            for a in e.to.iter().chain(&e.cc) {
                if !is_mine(a) && !to.iter().chain(&cc).any(|b| b.same(&a.email)) { cc.push(a.clone()); }
            }
        }
        let mut d = Self::new(start);
        let intro = quoted.intro.replace("{date}", quoted.date).replace("{from}", e.from.shown());
        d.body = format!("\n\n{intro}\n{}{}", quote(&mail.text, d.format), d.body);
        Self { to: join_addresses(&to), cc: join_addresses(&cc), subject: prefixed("Re: ", &e.subject), references: answered(mail), ..d }
    }

    /// `mail` sent on to someone else; `header`: what is written over it (who wrote it, when, to whom).
    pub fn forward(start: Start, mail: &Mail, header: &str) -> Self {
        let d = Self::new(start);
        let body = format!("{}\n\n{header}\n\n{}\n", d.body, literal(mail.text.trim_end(), d.format));
        Self { subject: prefixed("Fwd: ", &mail.envelope.subject), references: answered(mail), body, ..d }
    }

    /// The recipients, when the mail can be sent.
    pub fn check(&self) -> Result<Recipients, Problem> {
        let read = |field: &str| parse_addresses(field).map_err(Problem::BadAddress);
        let r = Recipients { to: read(&self.to)?, cc: read(&self.cc)?, bcc: read(&self.bcc)? };
        if r.to.is_empty() && r.cc.is_empty() && r.bcc.is_empty() { Err(Problem::NoRecipient) } else { Ok(r) }
    }

    /// The HTML it is sent as.
    pub fn to_html(&self) -> String {
        format!("<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><style>{STYLE}</style></head><body>{}</body></html>", crate::export::html(&self.body, self.format))
    }
}

/// Kept small: many mail programs drop most of a stylesheet.
const STYLE: &str = "body{font-family:sans-serif;line-height:1.5}blockquote{margin:0 0 0 .5em;padding-left:1em;border-left:3px solid #ccc;color:#555}\
pre,code{font-family:monospace;background:#f4f4f4}pre{padding:.6em}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:.3em .6em}.signature{color:#777}";

/// `Re: ` before a subject, once: the prefixes of other programs and languages are dropped.
fn prefixed(prefix: &str, subject: &str) -> String {
    let mut rest = subject.trim();
    while let Some((before, after)) = rest.split_once(':') {
        if !matches!(fold(before.trim()).as_str(), "re" | "ref" | "aw" | "tr" | "fw" | "fwd" | "wg") { break; }
        rest = after.trim_start();
    }
    format!("{prefix}{rest}")
}

/// The `References` of an answer to `mail`.
fn answered(mail: &Mail) -> Vec<String> {
    let e = &mail.envelope;
    e.references.iter().chain([&e.message_id]).filter(|id| !id.is_empty()).cloned().collect()
}

/// `text` quoted in a mail of `format`.
pub fn quote(text: &str, format: Format) -> String {
    let text = text.trim_end();
    match format {
        Format::Markdown => text.lines().map(|l| if l.is_empty() { ">\n".into() } else { format!("> {l}\n") }).collect(),
        Format::Org => format!("#+begin_quote\n{}\n#+end_quote\n", literal(text, format)),
    }
}

/// A text not written in `format` put in a mail of it: the lines its syntax would
/// read as headlines or keywords are left as text.
pub fn literal(text: &str, format: Format) -> String {
    if format == Format::Markdown { return text.to_string(); }
    text.lines().map(|l| {
        let stars = l.chars().take_while(|c| *c == '*').count();
        match l.get(stars..) {
            // A list written with stars
            Some(rest) if stars == 1 && rest.starts_with(' ') => format!("-{rest}"),
            Some(rest) if stars > 1 && rest.starts_with(' ') => format!(" {l}"),
            // A keyword works indented too: a space inside it
            _ if l.trim_start().starts_with("#+") => l.replacen("#+", "# +", 1).replacen("# ", "\u{200b}# ", 1),
            _ => l.to_string(),
        }
    }).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests;
