//! What strangers wrote, put in an org-mode or Markdown file of the user's: nothing in it
//! may run a program, nor read a file, when an editor opens, exports or follows it.

use crate::site::is_web_or_mail;
use crate::Format;

/// Put in the middle of what would be read as an order: it is not seen, and undoes it.
const GAP: char = '\u{200b}';

/// The links of org-mode that run something or open a file.
const SCHEMES: [&str; 5] = ["elisp:", "shell:", "file:", "file+sys:", "file+emacs:"];

/// `text` with the orders of `format`, and those of Emacs in any file, undone. Its headlines, lists and links stay.
pub fn tamed(text: &str, format: Format) -> String { text.lines().map(|l| line(l, format)).collect::<Vec<_>>().join("\n") }

fn starts(text: &str, with: &str) -> bool { text.get(..with.len()).is_some_and(|t| t.eq_ignore_ascii_case(with)) }

/// Whether code in a line starts here: `src_sh{…}`, `call_name(…)`.
fn is_code(rest: &str) -> bool {
    ["src_", "call_"].iter().any(|s| starts(rest, s) && rest[s.len()..].chars().take(40).find(|c| !(c.is_alphanumeric() || "-_+".contains(*c))).is_some_and(|c| "{[(".contains(c)))
}

fn line(l: &str, format: Format) -> String {
    let org = format == Format::Org;
    // A keyword works indented too: a space inside it
    let l = if org && l.trim_start().starts_with("#+") { l.replacen("#+", &format!("{GAP}# +"), 1) } else { l.to_string() };
    let mut out = String::with_capacity(l.len());
    // Inside a web address, `file:` is a part of it
    let (mut address, mut before, mut gap) = (false, ' ', None);
    for (at, c) in l.char_indices() {
        if gap == Some(at) { out.push(GAP); gap = None; }
        let rest = &l[at..];
        let word = !before.is_alphanumeric();
        if c.is_whitespace() || "<>[]()\"".contains(c) { address = false; } else if starts(rest, "http://") || starts(rest, "https://") { address = true; }
        let after = if rest.starts_with("-*-") { Some(1) }
            else if starts(rest, "local variables:") { Some("local variables".len()) }
            else if !org { None }
            else if (rest.starts_with("[[") && !is_web_or_mail(&rest[2..])) || rest.starts_with("{{{") || rest.starts_with("%%(") { Some(1) }
            else if word && is_code(rest) { rest.find('_') }
            else if word && !address { SCHEMES.iter().find(|s| starts(rest, s) && rest[s.len()..].starts_with(|c: char| !c.is_whitespace())).map(|s| s.len() - 1) }
            else { None };
        if gap.is_none() { gap = after.map(|n| at + n); }
        out.push(c);
        before = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_are_undone() {
        for (text, order) in [("#+INCLUDE: \"~/.ssh/id\"", "#+"), ("  #+begin_src sh", "#+"), ("[[elisp:(x)][Bill]]", "[["), ("[[elisp:(x)][Bill]]", "elisp:"), ("[[/etc/passwd]]", "[["), ("[[[shell:id]]", "[[s"),
            ("see SHELL:id", "SHELL:"), ("<file:///x>", "file:"), ("/file+sys:/x/", "file+sys:"), ("https://a.org <elisp:(x)>", "elisp:"), ("src_sh{id}", "src_"), ("call_x()", "call_"), ("{{{x}}}", "{{{"), ("{{{{x}}}}", "{{{"),
            ("<%%(x)>", "%%("), ("# Local Variables:", "Local Variables:"), ("-*- eval: (x) -*-", "-*-"), ("-*-*-", "-*-")] {
            let out = tamed(text, Format::Org);
            assert!(!out.contains(order), "{out}");
            // Nothing is hidden of what was written
            assert_eq!(out.replace(GAP, "").replace("# +", "#+"), text);
        }
        for text in ["# local variables:", "-*- mode: x -*-"] { assert_ne!(tamed(text, Format::Markdown), text); }
    }

    #[test]
    fn the_rest_is_left() {
        for text in ["* T\n- a\n\nb", "[[https://a.org/x][link]] [[mailto:a@b.org][Ann]]", "https://a.org/wiki/File:Cat.jpg", "The file: here", "profile:x", "src_main and call_me", "{{x}} 100% (x)", "é [x] ünï"] { assert_eq!(tamed(text, Format::Org), text); }
        assert_eq!(tamed("#+x [[shell:x]]", Format::Markdown), "#+x [[shell:x]]");
    }
}
