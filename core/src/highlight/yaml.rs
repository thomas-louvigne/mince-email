//! A YAML file in colour, as the settings are: its keys, texts, numbers, words and
//! comments. Each line by itself, but for the texts of several lines (`|`, `>`).

use super::{span_text, text, Node};

/// Each of `lines` cut into its pieces.
pub(super) fn lines(lines: &[&str]) -> Vec<Vec<Node>> {
    // The indent of the key whose text of several lines is read
    let mut block: Option<usize> = None;
    lines.iter().map(|line| {
        let indent = line.chars().take_while(|c| *c == ' ').count();
        if line.trim().is_empty() { return vec![text(*line)]; }
        if block.is_some_and(|of| indent > of) { return vec![span_text("y-str", *line)]; }
        let (nodes, opens) = self::line(line);
        block = opens.then_some(indent);
        nodes
    }).collect()
}

/// A line, and whether a text of several lines follows it.
fn line(line: &str) -> (Vec<Node>, bool) {
    if matches!(line.trim_end(), "---" | "...") { return (vec![span_text("mk", line)], false); }
    let (code, comment) = line.split_at(comment_at(line));
    let mut out = vec![];
    let mut rest = code;
    // The items of a list, one in the other
    loop {
        let start = rest.len() - rest.trim_start().len();
        if !(rest[start..].starts_with("- ") || rest[start..].trim_end() == "-") { break; }
        out.extend([text(&rest[..start]), span_text("mk", "-")]);
        rest = &rest[start + 1..];
    }
    if let Some(colon) = key_end(rest) {
        let start = rest.len() - rest.trim_start().len();
        out.extend([text(&rest[..start]), span_text("y-key", &rest[start..colon]), span_text("mk", ":")]);
        rest = &rest[colon + 1..];
    }
    let value = rest.trim();
    let opens = value.starts_with(['|', '>']) && value[1..].chars().all(|c| matches!(c, '+' | '-') || c.is_ascii_digit());
    if opens { out.push(span_text("mk", rest)); } else { values(rest, &mut out); }
    if !comment.is_empty() { out.push(span_text("blk-comment", comment)); }
    (out, opens)
}

/// The places of the chars of `s` that are in no quotes; a quote opens only where a value may begin.
fn bare(s: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let (mut quote, mut before, mut escaped) = (None, ' ', false);
    s.char_indices().filter(move |&(_, c)| {
        let was = quote;
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) => if c == q { quote = None; },
            None if matches!(c, '"' | '\'') && matches!(before, ' ' | '[' | '{' | ',') => quote = Some(c),
            None => {}
        }
        before = c;
        was.is_none() && quote.is_none()
    })
}

fn comment_at(s: &str) -> usize { bare(s).find(|&(i, c)| c == '#' && (i == 0 || s[..i].ends_with([' ', '\t']))).map_or(s.len(), |(i, _)| i) }

/// The place of the `:` after a key, when `s` begins with one.
fn key_end(s: &str) -> Option<usize> {
    if s.trim_start().starts_with(['[', '{']) { return None; }
    bare(s).find(|&(i, c)| c == ':' && (i + 1 == s.len() || s[i + 1..].starts_with(' '))).map(|(i, _)| i).filter(|i| !s[..*i].trim().is_empty())
}

/// A value, or those of a list or a table on one line (`[a, 2]`, `{a: 2}`).
fn values(s: &str, out: &mut Vec<Node>) {
    if !s.trim_start().starts_with(['[', '{']) { return value(s, out); }
    let mut from = 0;
    for (i, c) in bare(s).filter(|(_, c)| matches!(c, '[' | ']' | '{' | '}' | ',')) {
        entry(&s[from..i], out);
        out.push(span_text("mk", c.to_string()));
        from = i + 1;
    }
    entry(&s[from..], out);
}

fn entry(s: &str, out: &mut Vec<Node>) {
    let Some(colon) = key_end(s) else { return value(s, out) };
    let start = s.len() - s.trim_start().len();
    out.extend([text(&s[..start]), span_text("y-key", &s[start..colon]), span_text("mk", ":")]);
    value(&s[colon + 1..], out);
}

fn value(s: &str, out: &mut Vec<Node>) {
    let v = s.trim();
    let class = if v.starts_with(['"', '\'']) { "y-str" }
        else if matches!(v, "true" | "false" | "null" | "~") { "y-word" }
        else if v.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.')) && v.parse::<f64>().is_ok() { "y-num" }
        else { return if !s.is_empty() { out.push(text(s)); } };
    let start = s.len() - s.trim_start().len();
    out.extend([text(&s[..start]), span_text(class, v), text(&s[start + v.len()..])]);
}

#[cfg(test)]
mod tests {
    use super::super::{yaml, Marks};

    /// Each line with its classes around its pieces; the text itself must be unchanged.
    fn shown(source: &str) -> Vec<String> {
        let lines = yaml(source, &Marks::default());
        assert_eq!(lines.iter().map(|l| l.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n"), source);
        lines.iter().map(|l| l.iter().map(|r| if r.class.is_empty() { r.text.clone() } else { format!("<{} {}>", r.class, r.text) }).collect()).collect()
    }

    #[test]
    fn keys_values_and_comments() {
        assert_eq!(shown("# top\nlanguage: fr # mine\nsize: 15\n  on: true\nurl: http://a.org/#x\n---"), [
            "<blk-comment # top>", "<y-key language><mk :> fr <blk-comment # mine>", "<y-key size><mk :> <y-num 15>", "  <y-key on><mk :> <y-word true>",
            "<y-key url><mk :> http://a.org/#x", "<mk --->",
        ]);
    }

    #[test]
    fn quotes_hide_what_they_hold() {
        assert_eq!(shown(r#"a: "x: \" # y" # z"#), [r#"<y-key a><mk :> <y-str "x: \" # y"> <blk-comment # z>"#]);
        assert_eq!(shown("'k: 1': it's 'fine' # c"), ["<y-key 'k: 1'><mk :> it's 'fine' <blk-comment # c>"]);
    }

    #[test]
    fn lists() {
        assert_eq!(shown("- a\n- - 2\n- k: v\n-\nkeys: [\"é, b\", -1, {x: ~}]\nnone: []"), [
            "<mk -> a", "<mk -> <mk -> <y-num 2>", "<mk -> <y-key k><mk :> v", "<mk ->",
            "<y-key keys><mk :> <mk [><y-str \"é, b\"><mk ,> <y-num -1><mk ,> <mk {><y-key x><mk :> <y-word ~><mk }><mk ]>", "<y-key none><mk :> <mk [><mk ]>",
        ]);
    }

    #[test]
    fn a_text_of_several_lines() {
        assert_eq!(shown("s: |-\n  Tom: 1\n\n  # no\nt: 2"), ["<y-key s><mk :><mk  |->", "<y-str   Tom: 1>", "", "<y-str   # no>", "<y-key t><mk :> <y-num 2>"]);
    }

    #[test]
    fn what_is_being_typed() {
        for s in ["", ":", "a", "a:", "\"", "a: \"x", "a: 'é", "[", "a: [1, ", "a: {b: ", "-", "- ", "a: |", "#", "\t- x", "a: \"\\", "é: ü: 1", "---x"] { shown(s); }
    }
}
