//! The tables of the CSV files (RFC 4180), whatever program wrote them.

/// The text of a file: UTF-8, else the letters of Windows that older programs write.
pub fn decode(bytes: &[u8]) -> String {
    const WINDOWS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    let text = String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| bytes.iter().map(|b| match b { 0x80..=0x9f => WINDOWS.chars().nth(usize::from(b - 0x80)).unwrap_or_default(), b => char::from(*b) }).collect());
    text.strip_prefix('\u{feff}').map(String::from).unwrap_or(text)
}

/// The rows of `text`, the empty ones left out; what separates the columns is told by the first row.
pub fn rows(text: &str) -> Vec<Vec<String>> {
    // One quote out of two opens: the parts between them are out and in by turns
    let head: String = text.split('"').enumerate().scan(false, |ended, (i, part)| {
        if *ended { return None; }
        if i % 2 == 1 { return Some(""); }
        *ended = part.contains('\n');
        Some(part.split('\n').next().unwrap_or_default())
    }).collect();
    let mark = [',', ';', '\t'].into_iter().rev().max_by_key(|m| head.matches(*m).count()).unwrap_or(',');
    let (mut all, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => { chars.next(); cell.push('"'); }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\n' if !quoted => { row.push(std::mem::take(&mut cell)); all.push(std::mem::take(&mut row)); }
            c if c == mark && !quoted => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    row.push(cell);
    all.push(row);
    all.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables() {
        assert_eq!(rows("a,b\r\n\"x, \"\"y\"\"\",\"1\n2\"\r\n,\n3,"), [["a", "b"], ["x, \"y\"", "1\n2"], ["3", ""]]);
        assert_eq!(rows("\"a,b,c\";d\n1;2,5\n"), [["a,b,c", "d"], ["1", "2,5"]]);
        assert_eq!(rows("a\tb\n5\" 2\tc"), [["a", "b"], ["5\" 2", "c"]]);
        assert!(rows("").is_empty() && rows("\n\n").is_empty());
    }

    #[test]
    fn letters() {
        assert_eq!(decode("\u{feff}Zoé".as_bytes()), "Zoé");
        assert_eq!(decode(b"Zo\xe9 \x80 \x92"), "Zoé € ’");
    }
}
