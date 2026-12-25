//! A whole text cut into coloured pieces, line by line: the classes of the
//! highlighting, with the search, the region and the cursor over them.

use super::{block_lines, code_lines, lines, Node};
use crate::Format;

/// What is marked in the text, by ranges of chars.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    /// Class `found`.
    pub found: Vec<(usize, usize)>,
    /// Class `current`, one of `found`.
    pub current: Option<(usize, usize)>,
    /// Class `region`.
    pub region: Option<(usize, usize)>,
    /// Class `caret`, on its char; on an empty piece at the end of a line.
    pub caret: Option<usize>,
}

impl Marks {
    /// The classes of the char at `at`.
    fn classes(&self, at: usize) -> impl Iterator<Item = &'static str> {
        let within = |r: &(usize, usize)| r.0 <= at && at < r.1;
        [(self.found.iter().any(within), "found"), (self.current.as_ref().is_some_and(within), "current"),
            (self.region.as_ref().is_some_and(within), "region"), (self.caret == Some(at), "caret")].into_iter().filter(|(on, _)| *on).map(|(_, c)| c)
    }

    /// Where the classes may change.
    fn edges(&self) -> Vec<usize> {
        let ranges = self.found.iter().chain(&self.current).chain(&self.region).flat_map(|&(a, b)| [a, b]);
        let mut edges: Vec<usize> = ranges.chain(self.caret.into_iter().flat_map(|c| [c, c + 1])).collect();
        edges.sort_unstable();
        edges.dedup();
        edges
    }
}

/// A piece of a line, its classes parted by spaces, the outer ones first.
#[derive(Debug, Clone, PartialEq)]
pub struct Run { pub class: String, pub text: String }

pub fn runs(text: &str, format: Format, marks: &Marks) -> Vec<Vec<Run>> {
    let all: Vec<&str> = text.split('\n').collect();
    let (code, blocks) = match format {
        Format::Markdown => (code_lines(&all, text), Default::default()),
        Format::Org => (Default::default(), block_lines(&all)),
    };
    let nodes = lines(&all, format, |n| code.contains_key(&n));
    marked(all.iter().zip(nodes).enumerate().map(|(n, (line, nodes))| {
        let mut pieces = vec![];
        match code.get(&n) {
            Some(class) => pieces.push(Run { class: class.to_string(), text: line.to_string() }),
            None => flatten(&nodes, blocks.get(&n).copied().unwrap_or_default(), &mut pieces),
        }
        pieces
    }), marks)
}

/// The same for a YAML file.
pub fn yaml(text: &str, marks: &Marks) -> Vec<Vec<Run>> {
    let all: Vec<&str> = text.split('\n').collect();
    marked(super::yaml::lines(&all).iter().map(|nodes| { let mut pieces = vec![]; flatten(nodes, "", &mut pieces); pieces }), marks)
}

/// The pieces of each line cut where the marks change.
fn marked(lines: impl Iterator<Item = Vec<Run>>, marks: &Marks) -> Vec<Vec<Run>> {
    let edges = marks.edges();
    let mut start = 0;
    lines.map(|pieces| {
        let mut out = vec![];
        let mut at = start;
        for p in pieces { at = cut(p, at, &edges, marks, &mut out); }
        if marks.caret == Some(at) {
            // At the end of a heading, as high as its letters
            let heading = out.first().and_then(|r: &Run| r.class.split(' ').find(|c| ["h1", "h2", "h3"].contains(c)).map(|c| format!("{c} "))).unwrap_or_default();
            out.push(Run { class: format!("{heading}caret"), text: String::new() });
        }
        start = at + 1;
        out
    }).collect()
}

fn flatten(nodes: &[Node], under: &str, out: &mut Vec<Run>) {
    for node in nodes {
        match node {
            Node::Text(t) if t.is_empty() => {}
            Node::Text(t) => out.push(Run { class: under.to_string(), text: t.clone() }),
            Node::Span { class, children } => flatten(children, format!("{under} {class}").trim_start(), out),
        }
    }
}

/// `piece`, at `at` of the text, cut where the marks change; the place after it.
fn cut(piece: Run, at: usize, edges: &[usize], marks: &Marks, out: &mut Vec<Run>) -> usize {
    let chars: Vec<char> = piece.text.chars().collect();
    let end = at + chars.len();
    let mut from = at;
    for to in edges.iter().copied().filter(|e| at < *e && *e < end).chain([end]) {
        let class = marks.classes(from).fold(piece.class.clone(), |all, c| if all.is_empty() { c.into() } else { format!("{all} {c}") });
        out.push(Run { class, text: chars[from - at..to - at].iter().collect() });
        from = to;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str, format: Format, marks: &Marks) -> Vec<String> {
        runs(text, format, marks).iter().map(|l| l.iter().map(|r| format!("{}[{}]", r.class, r.text)).collect::<String>()).collect()
    }

    #[test]
    fn classes_of_both_formats() {
        let text = |lines: Vec<Vec<Run>>| lines.iter().map(|l| l.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n");
        for (source, format, n, class) in [("* T\n*b* x", Format::Org, 0, "h1"), ("* T\n*b* x", Format::Org, 1, "em-b"), ("#+begin_quote\nq\n#+end_quote", Format::Org, 1, "blk-quote"), ("```\n**x**\n```", Format::Markdown, 1, "md-code")] {
            let lines = runs(source, format, &Marks::default());
            assert!(lines[n].iter().any(|r| r.class.contains(class)), "{class}: {lines:?}");
            assert_eq!(text(lines), source);
        }
    }

    #[test]
    fn marks_cut_the_pieces() {
        let marks = Marks { found: vec![(0, 2), (6, 8)], current: Some((6, 8)), region: Some((1, 4)), caret: Some(5) };
        assert_eq!(shown("ab cd\nab", Format::Org, &marks), ["found[a]found region[b]region[ c][d]caret[]", "found current[ab]"]);
        assert_eq!(shown("** T", Format::Org, &Marks { caret: Some(4), ..Marks::default() })[0].split("h2 caret[").count(), 2);
        assert_eq!(shown("é\n", Format::Org, &Marks { caret: Some(2), ..Marks::default() }), ["[é]", "caret[]"]);
    }
}
