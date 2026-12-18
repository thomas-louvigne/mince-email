//! A line of a page cut into the pieces its highlighting shows: headlines (their
//! stars, tags), links (their brackets, target and text), emphasis,
//! tags, tables, Markdown code, quotes and rules. Each piece has the class the
//! window's stylesheet draws (`h1`, `link-t`, `em-b`, `mk`…); the window writes
//! them as HTML, the terminal as colours: the same reading of the text in both.

use crate::links::{Found, Kind};
use crate::Format;

mod paragraph;
mod runs;
mod yaml;
pub use paragraph::lines;
pub use runs::{runs, yaml, Marks, Run};

/// A piece of a line: text, or a span of a class holding pieces.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Text(String),
    Span { class: String, children: Vec<Node> },
}

fn text(s: impl Into<String>) -> Node {
    Node::Text(s.into())
}

fn span(class: impl Into<String>, children: Vec<Node>) -> Node {
    Node::Span { class: class.into(), children }
}

fn span_text(class: &str, s: impl Into<String>) -> Node {
    span(class, vec![text(s)])
}

/// The line `line` of a page (no table drawn whole, no code block: see
/// `code_lines`) cut into its pieces; `lines` reads a whole page.
pub fn line(line: &str, format: Format) -> Vec<Node> {
    let chars: Vec<char> = line.chars().collect();
    let part = |a: usize, b: usize| chars[a..b].iter().collect::<String>();

    // Headline: its stars (`#` in Markdown)
    let mark = format.heading_mark();
    if let Some(stars) = format.heading_level(&chars) {
        let level = stars.min(6);
        let title_start = (stars + 1).min(chars.len());
        let (title, tags) = match crate::hashtags::headline_tags_range(&chars) {
            Some((a, b)) if a >= title_start => (part(title_start, a), vec![span("tags", tag_nodes(&part(a, b))), text(part(b, chars.len()))]),
            _ => (part(title_start, chars.len()), vec![]),
        };
        // The stars before the last, hidden when the setting asks it
        let mut star_nodes = vec![];
        if stars > 1 { star_nodes.push(span_text("h-lead", mark.to_string().repeat(stars - 1))); }
        star_nodes.push(text(mark.to_string()));
        let mut children = vec![span("h-stars", star_nodes)];
        if stars < chars.len() { children.push(text(" ")); }
        children.extend(inline(&title, format));
        children.extend(tags);
        return vec![span(format!("h{level}"), children)];
    }

    if format == Format::Markdown { return markdown_line(line, format); }

    // `#+FILETAGS: :a:b:`
    if let Some(v) = crate::hashtags::filetags_value_start(&chars) {
        return vec![span_text("kw", part(0, v)), span("tags", tag_nodes(&part(v, chars.len())))];
    }

    // `#+TITLE: …`, `#+DATE: …` (any keyword): the keyword dimmed, the value as text
    let indent = chars.iter().take_while(|c| c.is_whitespace()).count();
    let name = chars[indent..].strip_prefix(&['#', '+'])
        .map(|rest| rest.iter().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-')).count());
    if let Some(n) = name.filter(|&n| n > 0 && chars.get(indent + 2 + n) == Some(&':')) {
        let end = indent + 3 + n;
        let mut out = vec![span_text("kw", part(0, end))];
        out.extend(inline(&part(end, chars.len()), format));
        return out;
    }

    // Table line
    if line.trim_start().starts_with('|') {
        return vec![span_text("tbl", line)];
    }

    inline(line, format)
}

/// Org-mode tags (`:a:b:`), the separators as they are.
fn tag_nodes(s: &str) -> Vec<Node> {
    let mut out = vec![];
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut Vec<Node>| {
        if word.is_empty() { return; }
        out.push(span_text("tag-t", word.as_str()));
        word.clear();
    };
    for c in s.chars() {
        if crate::hashtags::is_tag_char(c) { word.push(c); } else { flush(&mut word, &mut out); out.push(text(c.to_string())); }
    }
    flush(&mut word, &mut out);
    merge(out)
}

/// The inline markup of a piece of text (links, emphasis, tags…), as in a paragraph.
pub fn inline(s: &str, format: Format) -> Vec<Node> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    let md = format == Format::Markdown;
    while i < chars.len() {
        // A timestamp `<2026-11-24 Tue 14:05 +1w>` (`[…]` inactive), in both formats
        if matches!(chars[i], '<' | '[') && let Some((a, b, _)) = crate::edit::stamp_around(&chars, i) && a == i {
            out.push(stamp(&chars[a..b]));
            i = b;
            continue;
        }
        // A footnote `[fn:1]`, `[^1]` (`fn-def` starting its definition)
        if chars[i] == '[' && let Some(n) = crate::footnotes::at(&chars, i, format) {
            out.push(span_text(if n.definition { "fn fn-def" } else { "fn" }, chars[i..n.end].iter().collect::<String>()));
            i = n.end;
            continue;
        }
        // A link `[[…]]` (and the extended ones: `[[a|b]]`, `[texte](Page.md)`)
        if chars[i] == '[' && let Some(f) = link_on_line(&chars, i, format) {
            out.push(link(&chars, &f, format));
            i = f.end;
            continue;
        }
        // Markdown: `code`, **bold**, __bold__, *italic*, _italic_, ~~struck~~
        if md {
            if let Some((node, len)) = inline_markup(&chars, i, format) {
                out.push(node);
                i += len;
                continue;
            }
            out.push(text(chars[i].to_string()));
            i += 1;
            continue;
        }
        // :tag: in the text
        if chars[i] == ':' && let Some((_, end)) = crate::hashtags::text_tags_at(&chars, i) {
            out.push(span("tags", tag_nodes(&chars[i..end].iter().collect::<String>())));
            i = end;
            continue;
        }
        let emphasis = match chars[i] {
            '*' => Some("em-b"),
            // Not inside a word: `12/05/2026`, `1+2+3`
            '/' if i == 0 || !chars[i - 1].is_alphanumeric() => Some("em-i"),
            '+' if i == 0 || !chars[i - 1].is_alphanumeric() => Some("em-s"),
            '_' => Some("em-u"),
            _ => None,
        };
        if let Some(class) = emphasis && let Some((node, len)) = em(&chars, i, chars[i], class, format) {
            out.push(node);
            i += len;
            continue;
        }
        out.push(text(chars[i].to_string()));
        i += 1;
    }
    merge(out)
}

/// A timestamp in pieces: its date, day name and time each in their class, the
/// brackets as markup, the rest (repeater, warning) dimmed.
fn stamp(chars: &[char]) -> Node {
    let inner: String = chars[1..chars.len() - 1].iter().collect();
    let mut children = vec![span_text("mk", chars[0].to_string())];
    let mut word = String::new();
    let mut first = true;
    let mut push = |w: &mut String, children: &mut Vec<Node>| {
        if w.is_empty() { return; }
        let class = if std::mem::take(&mut first) { "ts-date" }
            else if w.starts_with(|c: char| c.is_ascii_digit()) && w.contains(':') { "ts-time" }
            else if w.chars().all(|c| c.is_alphabetic() || c == '.') { "ts-day" }
            else { "ts-rest" };
        children.push(span_text(class, std::mem::take(w)));
    };
    for c in inner.chars() {
        if c.is_whitespace() { push(&mut word, &mut children); children.push(text(c.to_string())); } else { word.push(c); }
    }
    push(&mut word, &mut children);
    children.push(span_text("mk", chars[chars.len() - 1].to_string()));
    span(if chars[0] == '<' { "ts" } else { "ts ts-off" }, merge(children))
}

/// The text pieces next to each other made one.
fn merge(nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    for n in nodes {
        match (out.last_mut(), n) {
            (Some(Node::Text(a)), Node::Text(b)) => a.push_str(&b),
            (_, n) => out.push(n),
        }
    }
    out
}

/// The link starting at `start`, if one does: closed on its line, as following a link reads it.
fn link_on_line(chars: &[char], start: usize, format: Format) -> Option<Found> {
    crate::links::link_starting(chars, start, format).filter(|f| !chars[start..f.end].contains(&'\n'))
}

/// The length of that link (to skip it).
fn link_len(chars: &[char], start: usize, format: Format) -> Option<usize> {
    link_on_line(chars, start, format).map(|f| f.end - start)
}

/// Whether org-mode lets an emphasis open at `start`: after a space or punctuation.
pub fn emphasis_opens(chars: &[char], start: usize) -> bool {
    start == 0 || chars[start - 1].is_whitespace() || "-({'\"".contains(chars[start - 1])
}

/// Whether org-mode lets an emphasis close at `end`: before a space or punctuation.
pub fn emphasis_closes(chars: &[char], end: usize) -> bool {
    chars.get(end + 1).is_none_or(|c| c.is_whitespace() || "-.,:!?;'\")}[".contains(*c))
}

/// The link found: its target (`link-t`) and text (`link-d`), the markup around
/// them (`mk`).
fn link(chars: &[char], f: &Found, format: Format) -> Node {
    let part = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
    let children = match f.kind {
        Kind::Org => {
            let inner_end = f.end - 2;
            let split = (f.start + 2..inner_end).find(|&j| chars[j] == ']' && chars[j + 1] == '[')
                .map(|j| (j, 2))
                .or_else(|| (format == Format::Markdown).then(|| (f.start + 2..inner_end).find(|&j| chars[j] == '|').map(|j| (j, 1))).flatten());
            match split {
                Some((j, n)) => vec![
                    span("mk", vec![text("[["), span_text("link-t", part(f.start + 2, j)), text(part(j, j + n))]),
                    span_text("link-d", part(j + n, inner_end)),
                    span_text("mk", "]]"),
                ],
                None => vec![
                    span_text("mk", "[["), span_text("link-t", part(f.start + 2, inner_end)), span_text("mk", "]]"),
                ],
            }
        }
        Kind::Markdown => {
            let close = (f.start + 1..f.end).find(|&j| chars[j] == ']' && chars.get(j + 1) == Some(&'(')).unwrap_or(f.start);
            vec![
                span_text("mk", "["),
                span_text("link-d", part(f.start + 1, close)),
                span("mk", vec![text("]("), span_text("link-t", part(close + 2, f.end - 1)), text(")")]),
            ]
        }
    };
    span("link", children)
}

/// Org-mode emphasis opening with `delim` at `start` (`*gras*`): its node and
/// the chars it takes. It may close on the next line, no further (as in org-mode),
/// and then only where org-mode reads it: `a_b` and `c_d` are no emphasis.
fn em(chars: &[char], start: usize, delim: char, class: &str, format: Format) -> Option<(Node, usize)> {
    if start + 2 >= chars.len() { return None; }
    let next = chars[start + 1];
    if next.is_whitespace() || next == delim { return None; }
    let mut i = start + 1;
    let mut next_line = false;
    while i < chars.len() {
        if chars[i] == '\n' {
            if next_line || !emphasis_opens(chars, start) { return None; }
            next_line = true;
        }
        // A link inside is drawn as a link: its target may hold the delimiter (`/[[a/b]]/`)
        if chars[i] == '[' && let Some(len) = link_len(chars, i, format) {
            i += len;
            continue;
        }
        if chars[i] == delim && !chars[i - 1].is_whitespace() && i > start + 1 && (!next_line || emphasis_closes(chars, i)) {
            let inner: String = chars[start + 1..i].iter().collect();
            let mut children = vec![span_text("mk", delim.to_string())];
            children.extend(inline(&inner, format));
            children.push(span_text("mk", delim.to_string()));
            return Some((span(class, children), i + 1 - start));
        }
        i += 1;
    }
    None
}

/// Whether a Markdown line is a rule: three or more `-`, `*` or `_` (spaces between allowed).
pub fn is_rule_line(t: &str) -> bool {
    let mut marks = t.chars().filter(|c| !c.is_whitespace());
    let Some(first @ ('-' | '*' | '_')) = marks.next() else { return false };
    let mut n = 1;
    for c in marks {
        if c != first { return false; }
        n += 1;
    }
    n >= 3
}

/// The lines of a Markdown page drawn as they are, with their class: those of
/// its fenced code blocks (```` ``` ```` or `~~~` to the same, `md-code`), and
/// of its front matter (`---` on the first line, to the next `---`, `kw`).
pub fn code_lines(lines: &[&str], text: &str) -> std::collections::HashMap<usize, &'static str> {
    let mut out = std::collections::HashMap::new();
    let mut n = crate::frontmatter::lines(text).map_or(0, |(_, end)| end);
    out.extend((0..n).map(|i| (i, "kw")));
    let mut fence: Option<&str> = None;
    while n < lines.len() {
        let t = lines[n].trim_start();
        match fence {
            None if t.starts_with("```") || t.starts_with("~~~") => {
                fence = Some(&t[..3]);
                out.insert(n, "md-code");
            }
            Some(f) => {
                out.insert(n, "md-code");
                if t.trim_end() == f || (t.starts_with(f) && t[3..].trim_start_matches(f.chars().next().unwrap_or('`')).trim().is_empty()) {
                    fence = None;
                }
            }
            None => {}
        }
        n += 1;
    }
    out
}

/// The lines inside org-mode's quote and comment blocks (not their `#+begin_…`
/// and `#+end_…` lines), with their class: `blk-quote` or
/// `blk-comment`. A block never closed is none.
pub fn block_lines(lines: &[&str]) -> std::collections::HashMap<usize, &'static str> {
    let mut out = std::collections::HashMap::new();
    let mut open: Option<(usize, &str)> = None;
    for (n, l) in lines.iter().enumerate() {
        let t = l.trim().to_lowercase();
        match open {
            None => for kind in ["quote", "comment"] {
                if t == format!("#+begin_{kind}") || t.starts_with(&format!("#+begin_{kind} ")) { open = Some((n, kind)); }
            },
            Some((from, kind)) if t == format!("#+end_{kind}") => {
                let class = if kind == "quote" { "blk-quote" } else { "blk-comment" };
                out.extend((from + 1..n).map(|i| (i, class)));
                open = None;
            }
            _ => {}
        }
    }
    out
}

/// A line of a Markdown page that is no headline: a rule (`---`), a quote
/// (`> `), a table line, a checkbox, or a paragraph line.
fn markdown_line(line: &str, format: Format) -> Vec<Node> {
    let t = line.trim();
    if is_rule_line(t) {
        return vec![span_text("kw", line)];
    }
    if line.trim_start().starts_with('>') {
        return vec![span("md-quote", inline(line, format))];
    }
    if line.trim_start().starts_with('|') {
        return vec![span_text("tbl", line)];
    }
    // A checkbox, drawn as a TODO keyword: `[ ]` to do, `[x]` done
    let chars: Vec<char> = line.chars().collect();
    if let Some((at, done)) = crate::todo::checkbox(&chars) {
        let part = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
        let mut out = vec![text(part(0, at - 1)), span_text(if done { "done" } else { "todo" }, part(at - 1, at + 2))];
        out.extend(inline(&part(at + 2, chars.len()), format));
        return merge(out);
    }
    inline(line, format)
}

/// The inline Markdown markup opening at `i`, and the chars it takes.
fn inline_markup(chars: &[char], i: usize, format: Format) -> Option<(Node, usize)> {
    if chars[i] == '`' && let Some(len) = closing(chars, i, &['`'], true, format) {
        return Some((span_text("md-code", chars[i..i + len].iter().collect::<String>()), len));
    }
    const DELIMS: [(&[char], &str); 5] =
        [(&['*', '*'], "em-b"), (&['_', '_'], "em-b"), (&['~', '~'], "em-s"), (&['*'], "em-i"), (&['_'], "em-i")];
    let found = matches!(chars[i], '*' | '_' | '~').then(|| DELIMS.into_iter()
        .filter(|(m, _)| chars[i..].starts_with(m))
        .find_map(|(m, class)| closing(chars, i, m, false, format).map(|len| (m, class, len)))).flatten();
    let (m, class, len) = found?;
    let n = m.len();
    let inner: String = chars[i + n..i + len - n].iter().collect();
    let m: String = m.iter().collect();
    let mut children = vec![span_text("mk", m.as_str())];
    children.extend(inline(&inner, format));
    children.push(span_text("mk", m));
    Some((span(class, children), len))
}

/// The Markdown markup `delim` opening at `start` (not followed by a space, not
/// inside a word for `_`): the length up to its closing `delim` (not after a
/// space) included. `verbatim`: nothing inside is markup.
fn closing(chars: &[char], start: usize, delim: &[char], verbatim: bool, format: Format) -> Option<usize> {
    let n = delim.len();
    let open = start + n;
    if open >= chars.len() || chars[open].is_whitespace() { return None; }
    if delim[0] == '_' && start > 0 && chars[start - 1].is_alphanumeric() { return None; }
    let mut i = open;
    while i + n <= chars.len() {
        if !verbatim && chars[i] == '[' && let Some(len) = link_len(chars, i, format) {
            i += len;
            continue;
        }
        if chars[i..i + n] == delim[..] && i > open && (verbatim || !chars[i - 1].is_whitespace())
            // `**` does not close `*`
            && (verbatim || chars.get(i + n) != Some(&delim[0]))
        {
            let after = chars.get(i + n);
            if delim[0] == '_' && after.is_some_and(|c| c.is_alphanumeric()) { i += 1; continue; }
            return Some(i + n - start);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests;
