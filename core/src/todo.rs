//! The checkboxes of the lists.

/// The checkbox of the list item `line` (`- [ ] tâche`, `1. [x] fait`): the
/// position of the char in its box, and whether it is ticked (`x`, `X`).
pub fn checkbox(line: &[char]) -> Option<(usize, bool)> {
    let mut i = line.iter().take_while(|c| c.is_whitespace()).count();
    match line.get(i) {
        Some('-' | '+' | '*') => i += 1,
        Some(c) if c.is_ascii_digit() => {
            i += line[i..].iter().take_while(|c| c.is_ascii_digit()).count();
            if !matches!(line.get(i), Some('.' | ')')) { return None; }
            i += 1;
        }
        _ => return None,
    }
    if line.get(i) != Some(&' ') { return None; }
    i += line[i..].iter().take_while(|&&c| c == ' ').count();
    match (line.get(i), line.get(i + 1), line.get(i + 2)) {
        (Some('['), Some(c @ (' ' | 'x' | 'X')), Some(']')) if matches!(line.get(i + 3), Some(' ') | None) => Some((i + 1, *c != ' ')),
        _ => None,
    }
}

#[cfg(test)]
#[test]
fn checkboxes() {
    let at = |s: &str| checkbox(&s.chars().collect::<Vec<_>>());
    assert_eq!((at("- [ ] pain"), at("  2. [X] fini"), at("1) [x]")), (Some((3, false)), Some((6, true)), Some((4, true))));
    for none in ["-[ ] x", "- [lien](a.md)", "- [x]y", "[ ] x", "1 [ ] x", ""] { assert_eq!(at(none), None, "{none}"); }
}
