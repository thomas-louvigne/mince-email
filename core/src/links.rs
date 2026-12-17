//! Links to a place in a page, written as org-mode's search options
//! (`file:page.org::*Titre`): `[[Page::*Titre]]` leads to the headline `Titre` of
//! `Page`, `[[Page::cible]]` to its dedicated target `<<cible>>`. Without a page
//! (`[[*Titre]]`), the place is in the page the link is in.

use crate::Format;

/// Between the page and the place in it.
pub const SEPARATOR: &str = "::";

/// The page a link target names and the place in it: `Page::*Titre` →
/// (`Page`, `Some("*Titre")`), `*Titre` → (``, `Some("*Titre")`), `Page` →
/// (`Page`, `None`). Only for the targets that are not files or addresses.
pub fn split(target: &str) -> (&str, Option<&str>) {
    let t = target.trim();
    if let Some((page, place)) = t.split_once(SEPARATOR) {
        return (page.trim(), Some(place.trim()).filter(|p| !p.is_empty()));
    }
    if t.starts_with('*') || t.starts_with('#') { ("", Some(t)) } else { (t, None) }
}

/// How a link is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `[[target]]`, `[[target][text]]`, and in Markdown `[[target|text]]` and `[[Page#Titre]]`.
    Org,
    /// `[text](target)`, only in Markdown.
    Markdown,
}

/// A link of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Char range of the whole link.
    pub start: usize,
    pub end: usize,
    /// What it leads to, as org-mode writes it: `Page`, `Page::*Titre`, `*Titre`,
    /// `Page.md`, `https://…`, `./assets/a.png`.
    pub target: String,
    pub kind: Kind,
}

/// The link starting at `at` of a page of `format`, if one does. Markdown has those of org-mode too.
pub fn link_starting(chars: &[char], at: usize, format: Format) -> Option<Found> {
    let markdown = format == Format::Markdown;
    if chars.get(at) != Some(&'[') { return None; }
    if chars.get(at + 1) == Some(&'[') { return org_link(chars, at, markdown); }
    (markdown && (at == 0 || !matches!(chars[at - 1], '[' | '!' | '\\'))).then(|| markdown_link(chars, at)).flatten()
}

/// The link starting at `at` (`[[`), if it is closed (read by `link_at`).
fn org_link(chars: &[char], at: usize, markdown: bool) -> Option<Found> {
    let link = link_at(chars, at)?;
    let ((ts, te), end) = (link.target, link.end);
    // `[[Page|texte]]`: the text after the bar
    let te = if markdown { (ts..te).find(|&j| chars[j] == '|').unwrap_or(te) } else { te };
    let raw: String = chars[ts..te].iter().collect();
    let hash = (markdown && !raw.contains(SEPARATOR) && !raw.contains("://"))
        .then(|| (ts..te).find(|&j| chars[j] == '#'))
        .flatten()
        .filter(|&h| chars[ts..h].iter().any(|c| !c.is_whitespace()));
    let target = if let Some(h) = hash {
        // `[[Page#Titre]]`: org-mode's `Page::*Titre`
        let page: String = chars[ts..h].iter().collect();
        let place: String = chars[h + 1..te].iter().collect();
        format!("{}{SEPARATOR}*{}", page.trim(), place.trim())
    } else {
        raw.trim().to_string()
    };
    Some(Found { start: at, end, target, kind: Kind::Org })
}

/// The Markdown link `[texte](cible)` starting at `at`.
fn markdown_link(chars: &[char], at: usize) -> Option<Found> {
    let close = at + 1 + chars[at + 1..].iter().position(|&c| matches!(c, ']' | '[' | '\n'))?;
    if chars[close] != ']' || chars.get(close + 1) != Some(&'(') { return None; }
    let ds = close + 2;
    let (ps, pe, end) = if chars.get(ds) == Some(&'<') {
        let gt = ds + 1 + chars[ds + 1..].iter().position(|&c| matches!(c, '>' | '\n'))?;
        if chars[gt] != '>' || chars.get(gt + 1) != Some(&')') { return None; }
        (ds + 1, gt, gt + 2)
    } else {
        let paren = ds + chars[ds..].iter().position(|&c| c == ')' || c.is_whitespace())?;
        if chars[paren] != ')' { return None; }
        (ds, paren, paren + 1)
    };
    let dest: String = chars[ps..pe].iter().collect();
    let found = |target: String| Some(Found { start: at, end, target, kind: Kind::Markdown });
    if dest.is_empty() { return None; }
    if dest.contains("://") || dest.starts_with("mailto:") || dest.starts_with('#') || dest.starts_with('/')
        || dest.starts_with("../") {
        return found(dest);
    }
    // A page: `Page.md`, `./Page.md`, `Ma%20page.md#titre`
    let skip = if dest.starts_with("./") { 2 } else { 0 };
    let (file, place) = match dest[skip..].split_once('#') {
        Some((f, p)) => (f, Some(p)),
        None => (&dest[skip..], None),
    };
    let name = percent_decode(file);
    if crate::format::split_ext(&name).is_none() || name.contains('/') {
        let target = if skip == 2 { dest } else { format!("./{dest}") };
        return found(target);
    }
    let target = match place.map(percent_decode).filter(|p| !p.is_empty()) {
        Some(p) => format!("{name}{SEPARATOR}*{}", p.replace('-', " ")),
        None => name,
    };
    found(target)
}

/// The Markdown link `[texte](cible)` starting at `at`, read as loosely as
/// the export and images take it (a `"title"` after the target, `<cible>`):
/// its target, `%20` decoded unless it is an address, and where it ends.
pub fn markdown_target(chars: &[char], at: usize) -> Option<(String, usize)> {
    if chars.get(at) != Some(&'[') { return None; }
    let close = (at + 1..chars.len()).find(|&j| chars[j] == ']')?;
    if chars.get(close + 1) != Some(&'(') { return None; }
    let paren = (close + 2..chars.len()).find(|&j| chars[j] == ')')?;
    let dest: String = chars[close + 2..paren].iter().collect();
    let dest = dest.trim();
    let dest = dest.split_once(" \"").map_or(dest, |(d, _)| d).trim();
    let dest = dest.strip_prefix('<').and_then(|d| d.strip_suffix('>')).unwrap_or(dest);
    let target = if dest.contains("://") { dest.to_string() } else { percent_decode(dest) };
    Some((target, paren + 1))
}

/// The link to `target` written in `format`, showing `text` (none when empty):
/// `[[target][text]]`, or `[text](target)` with the target `%`-encoded.
/// `image`: a Markdown image, `![text](target)` (org-mode shows a link with
/// no description to an image as the image).
pub fn write(format: Format, target: &str, text: &str, image: bool) -> String {
    match format {
        Format::Org if text.is_empty() => format!("[[{target}]]"),
        Format::Org => format!("[[{target}][{text}]]"),
        Format::Markdown => format!("{}[{text}]({})", if image { "!" } else { "" }, percent_encode(target)),
    }
}

/// `%20` and the like decoded.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `target` as a Markdown link writes it: spaces and parentheses encoded. The `%` of an
/// address are its own.
pub fn percent_encode(target: &str) -> String {
    let address = target.contains("://") || target.starts_with("mailto:");
    if address { target.to_string() } else { target.replace('%', "%25") }.replace(' ', "%20").replace('(', "%28").replace(')', "%29")
}

/// A link `[[target]]` or `[[target][description]]` of a text, by char
/// positions: `start..end` is the whole link, `target` and `description` the
/// ranges of their text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub start: usize,
    pub end: usize,
    pub target: (usize, usize),
    pub description: Option<(usize, usize)>,
}

impl Link {
    /// The target as written (not trimmed).
    pub fn target(&self, chars: &[char]) -> String {
        chars[self.target.0..self.target.1].iter().collect()
    }
}

/// The link whose `[[` is at `start`, if a whole one is written there: a target
/// holding no bracket nor line break, then `]]`, or `][`, a description and `]]`.
/// This is how every part of the app reads links.
pub fn link_at(chars: &[char], start: usize) -> Option<Link> {
    if chars.get(start) != Some(&'[') || chars.get(start + 1) != Some(&'[') { return None; }
    let t0 = start + 2;
    let t1 = (t0..chars.len()).find(|&i| matches!(chars[i], '[' | ']' | '\n'))?;
    match (chars[t1], chars.get(t1 + 1)) {
        (']', Some(']')) => Some(Link { start, end: t1 + 2, target: (t0, t1), description: None }),
        (']', Some('[')) => {
            let d0 = t1 + 2;
            let d1 = (d0..chars.len().saturating_sub(1)).find(|&j| chars[j] == ']' && chars[j + 1] == ']')?;
            Some(Link { start, end: d1 + 2, target: (t0, t1), description: Some((d0, d1)) })
        }
        _ => None,
    }
}

/// The path a link target points to when it names a file: `file:x`, `./x`, `../x`,
/// `/x` or `~/x`.
pub fn file_target(target: &str) -> Option<&str> {
    let t = target.trim();
    let t = t.strip_prefix("file:").unwrap_or(t);
    let file = t.starts_with("./") || t.starts_with("../") || t.starts_with('/') || t.starts_with("~/");
    (file || target.trim().starts_with("file:")).then_some(t).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests;
