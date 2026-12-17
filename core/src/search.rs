//! Finding text in the page being written.

use crate::names::fold_char;

/// Char ranges of the occurrences of `query` in `chars`, without overlap.
/// Without `match_case`, case and accents do not count: "regle" finds "Règle".
pub fn find_all(chars: &[char], query: &str, match_case: bool) -> Vec<(usize, usize)> {
    let norm = |c: char| if match_case { c } else { fold_char(c) };
    let q: Vec<char> = query.chars().map(norm).collect();
    let mut found = Vec::new();
    if q.is_empty() { return found; }
    let mut i = 0;
    while i + q.len() <= chars.len() {
        let end = i + q.len();
        if chars[i..end].iter().zip(&q).all(|(&c, &k)| norm(c) == k) {
            found.push((i, end));
            i = end;
        } else {
            i += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Vec<char> { s.chars().collect() }

    #[test]
    fn finds_every_occurrence() {
        let t = c("Élan, élan ÉLAN aaa");
        assert_eq!(find_all(&t, "élan", false), vec![(0, 4), (6, 10), (11, 15)]);
        assert_eq!(find_all(&t, "élan", true), vec![(6, 10)]);
        assert_eq!(find_all(&t, "aa", false), vec![(16, 18)]);
        assert!(find_all(&t, "", false).is_empty());
        // Accents ignored too, unless matching case
        let t = c("La règle, les Règles, regle");
        assert_eq!(find_all(&t, "regle", false), vec![(3, 8), (14, 19), (22, 27)]);
        assert_eq!(find_all(&t, "regle", true), vec![(22, 27)]);
    }
}
