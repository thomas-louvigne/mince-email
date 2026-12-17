//! Text put in HTML.

/// `s` with the characters HTML reads as markup written as entities, so that it
/// shows as is, in the text and in attributes quoted with `'` or `"`.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() { push_escaped(&mut out, c); }
    out
}

/// Add `c` to `out`, escaped as `escape` does.
pub fn push_escaped(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        c => out.push(c),
    }
}

/// A plain text as HTML, its web addresses made into links.
pub fn linkify(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = ["https://", "http://"].iter().filter_map(|s| rest.find(s)).min() {
        out.push_str(&escape(&rest[..at]));
        rest = &rest[at..];
        let end = rest.find(|c: char| c.is_whitespace() || "<>\"|".contains(c)).unwrap_or(rest.len());
        // What ends the sentence is not of the address, nor the bracket around it
        let mut url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', ']']);
        if url.ends_with(')') && !url.contains('(') { url = url.trim_end_matches(')'); }
        let shown = escape(url);
        out.push_str(&format!("<a href=\"{shown}\">{shown}</a>"));
        rest = &rest[url.len()..];
    }
    out.push_str(&escape(rest));
    out
}

#[cfg(test)]
#[test]
fn addresses_become_links() {
    let link = |u: &str| format!("<a href=\"{u}\">{u}</a>");
    for (text, html) in [
        ("<b> & 'x'", "&lt;b&gt; &amp; &#39;x&#39;".to_string()),
        ("see https://x.org/a_(b), or (http://y.org).", format!("see {}, or ({}).", link("https://x.org/a_(b)"), link("http://y.org"))),
        ("<https://x.org?a=1&b=\">", format!("&lt;{}&quot;&gt;", link("https://x.org?a=1&amp;b="))),
    ] {
        assert_eq!(linkify(text), html);
    }
}
