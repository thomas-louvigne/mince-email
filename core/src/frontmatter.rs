//! The front matter of a Markdown page: YAML between two `---` lines at its top.

/// The lines of `text`'s front matter (between the `---` lines), and the index
/// of the line after it. `None` when the page has none.
pub fn lines(text: &str) -> Option<(Vec<&str>, usize)> {
    let mut all = text.split('\n');
    if all.next()?.trim_end() != "---" { return None; }
    let mut inside = Vec::new();
    for l in all {
        if matches!(l.trim_end(), "---" | "...") { let n = inside.len() + 2; return Some((inside, n)); }
        inside.push(l);
    }
    None
}

#[cfg(test)]
#[test]
fn the_lines_at_the_top() {
    assert_eq!(lines("---\ntitle: x\ntags: a\n---\n# Corps"), Some((vec!["title: x", "tags: a"], 4)));
    assert!(lines("# Pas d'en-tête\n---\ntitle: x\n---").is_none() && lines("---\ntitle: x\n").is_none());
}
