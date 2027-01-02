//! The filters proposed under the field of a search: what each button types there.

/// The keys of their names; the key with `_typed` after it gives what is typed: a value
/// is awaited after a `:`, the others are whole.
pub const FILTERS: [&str; 7] = ["filter_from", "filter_to", "filter_subject", "filter_date", "filter_attachment", "filter_unread", "filter_regex"];

/// Whether `text` has the filter `typed`, whole.
pub fn has(text: &str, typed: &str) -> bool { !typed.ends_with(':') && text.split_whitespace().any(|w| w == typed) }

/// `text` once the button of the filter `typed` is pressed: with it at the end, or without
/// it if it was there.
pub fn toggled(text: &str, typed: &str) -> String {
    if has(text, typed) { return text.split_whitespace().filter(|w| *w != typed).collect::<Vec<_>>().join(" "); }
    let text = text.trim_end();
    // Pressed twice, or another one instead: nothing was typed after the first
    let text = match text.rsplit_once(' ').unwrap_or(("", text)) { (before, last) if last.ends_with(':') => before.trim_end(), _ => text };
    format!("{text}{}{typed}", if text.is_empty() { "" } else { " " })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Texts;
    use crate::query::Query;

    #[test]
    fn every_button_types_a_filter() {
        for code in ["en", "fr"] {
            let texts = Texts::built_in(code);
            for key in FILTERS {
                let typed = texts.get(&format!("{key}_typed")).to_string();
                let value = if !typed.ends_with(':') { "" } else if key == "filter_date" { "2023" } else { "x" };
                let asked = Query::strict(&format!("{typed}{value}"));
                assert!(asked.is_ok_and(|q| !q.is_text() || key == "filter_subject"), "{code} {key}");
            }
        }
    }

    #[test]
    fn put_then_taken_away() {
        assert_eq!(toggled("", "de:"), "de:");
        assert_eq!(toggled("de:paul ", "pj:oui"), "de:paul pj:oui");
        assert!(has("de:paul pj:oui x", "pj:oui") && !has("de:paul", "de:") && !has("pj:ouix", "pj:oui"));
        assert_eq!(toggled("de:paul pj:oui x", "pj:oui"), "de:paul x");
        assert_eq!((toggled("x de:", "de:"), toggled("de:", "à:")), ("x de:".into(), "à:".into()));
    }
}
