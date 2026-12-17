//! How the `:tags:` of org-mode are read, to draw them.

/// Letters, digits, `_ @ # %` as in org-mode, and `-`.
pub fn is_tag_char(c: char) -> bool { c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '%' | '-') }

/// In a `#+FILETAGS:` line, the index where its value starts (after the keyword).
pub fn filetags_value_start(line: &[char]) -> Option<usize> {
    const KW: &str = "#+filetags:";
    let indent = line.iter().take_while(|c| c.is_whitespace()).count();
    let n = KW.chars().count();
    let head: String = line.get(indent..indent + n)?.iter().collect();
    head.eq_ignore_ascii_case(KW).then_some(indent + n)
}

/// In a headline, the range of its `:a:b:` tags (the last word, between colons).
pub fn headline_tags_range(line: &[char]) -> Option<(usize, usize)> {
    let stars = line.iter().take_while(|&&c| c == '*').count();
    if stars == 0 || line.get(stars) != Some(&' ') { return None; }
    let mut end = line.len();
    while end > stars && line[end - 1].is_whitespace() { end -= 1; }
    let mut start = end;
    while start > stars && !line[start - 1].is_whitespace() { start -= 1; }
    let block = &line[start..end];
    let valid = block.len() >= 3 && block[0] == ':' && block[block.len() - 1] == ':'
        && block.iter().all(|&c| c == ':' || is_tag_char(c));
    valid.then_some((start, end))
}

/// Tags written in the text as `:a:` or `:a:b:` starting at `i` (preceded by a space or an
/// opening bracket, followed by a space or a punctuation mark — so `10:30:` and `http://`
/// are not tags). Returns the char range of each tag and the index just after the last `:`.
pub fn text_tags_at(chars: &[char], i: usize) -> Option<(Vec<(usize, usize)>, usize)> {
    if chars.get(i) != Some(&':') { return None; }
    if i > 0 && !(chars[i - 1].is_whitespace() || "([{\"'".contains(chars[i - 1])) { return None; }
    let mut tags = Vec::new();
    let mut j = i + 1;
    loop {
        let a = j;
        while j < chars.len() && is_tag_char(chars[j]) { j += 1; }
        if j == a || chars.get(j) != Some(&':') { return None; }
        tags.push((a, j));
        j += 1;
        if !chars.get(j).is_some_and(|&c| is_tag_char(c)) { break; }
    }
    let ends = chars.get(j).is_none_or(|&c| c.is_whitespace() || ".,;!?)]}\"'".contains(c));
    ends.then_some((tags, j))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Vec<char> { s.chars().collect() }

    #[test]
    fn tags_of_headlines_and_files() {
        assert_eq!((filetags_value_start(&c(" #+filetags: :a:")), filetags_value_start(&c("#+title: x"))), (Some(12), None));
        assert_eq!((headline_tags_range(&c("* T :x: titre :h:mon-tag: ")), headline_tags_range(&c("** T")), headline_tags_range(&c("T :h:"))), (Some((14, 25)), None, None));
    }

    #[test]
    fn tags_in_the_text() {
        let at = |s: &str| { let chars = c(s); text_tags_at(&chars, s.find(':').unwrap()).map(|(tags, _)| tags.into_iter().map(|(a, b)| chars[a..b].iter().collect()).collect::<Vec<String>>()) };
        assert_eq!((at("voir :ex: et"), at("(:y:mon-tag:),")), (Some(vec!["ex".into()]), Some(vec!["y".into(), "mon-tag".into()])));
        for none in ["10:30: x", "http://u", "fin:no:", ":a:b"] { assert_eq!(at(none), None, "{none}"); }
    }
}
