//! The mails whose HTML is made so that reading it takes minutes, or hours: elements in
//! elements without end, mostly. Only their text is shown.

use html2text::{Element, Handle, RcDom};
use html5ever::tendril::TendrilSink;
use std::time::{Duration, Instant};

/// Browsers stop there too.
const DEEPEST: usize = 512;

/// Whether the elements of `source` are in one another further than `DEEPEST`, or it takes far
/// longer to read than its size asks for. It is read piece by piece: such a mail is never read whole.
pub fn is_meant(source: &str) -> bool {
    let mut parser = html5ever::parse_document(RcDom::default(), Default::default());
    let mut rest = source;
    // An honest mail takes a third of the second part at most
    let (start, longest) = (Instant::now(), Duration::from_secs(1) + Duration::from_micros(source.len() as u64 / 2));
    while !rest.is_empty() {
        // Small at first, each piece is followed by a look at all there is; larger on, not to look too often
        let piece = ((source.len() - rest.len()) / 64).clamp(1 << 12, 1 << 15);
        let (now, later) = rest.split_at(rest.floor_char_boundary(piece));
        rest = later;
        parser.process(now.into());
        if deeper(&parser.tokenizer.sink.sink.document) || start.elapsed() > longest { return true; }
    }
    false
}

fn deeper(document: &Handle) -> bool {
    let mut todo = vec![(document.clone(), 0)];
    while let Some((node, depth)) = todo.pop() {
        if depth > DEEPEST { return true; }
        todo.extend(node.children.borrow().iter().map(|c| (c.clone(), depth + 1)));
        if let Element { template_contents, .. } = &node.data { todo.extend(template_contents.borrow().iter().map(|c| (c.clone(), depth + 1))); }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mails_made_to_harm_are_told() {
        let many = |piece: &str, times: usize| piece.repeat(times);
        // Closed across one another, put out of a table, opened again by each paragraph
        for trap in [many("<div>", 200_000), many("<table><td>", 200_000), many("<div><marquee></div></marquee>", 200_000), many("<template>", 200_000), many("<table>x", 200_000),
            (0..50_000).map(|n| format!("<p><b id={n}>")).collect()] { assert!(is_meant(&trap), "{}", &trap[..20]); }
        for fine in [many("<p>é<br>", 5_000), many("<div>a</div>", 5_000), format!("<table>{}</table>", many("<tr><td><b>x", 5_000)), many("<blockquote>", 100), String::new()] { assert!(!is_meant(&fine)); }
    }
}
