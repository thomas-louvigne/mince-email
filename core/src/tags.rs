//! The colours given to the tags, by their names: the same one in every account.

use crate::folders::{inside, renamed};
use crate::mail::Folder;
use std::collections::BTreeMap;

/// Those of the themes; blue is that of their links.
pub const COLORS: [&str; 7] = ["red", "orange", "yellow", "green", "cyan", "blue", "purple"];

pub type Colors = BTreeMap<String, String>;

/// The colour of `tag`; none for one typed in the file that is not of `COLORS`.
pub fn color(colors: &Colors, tag: &str) -> Option<&'static str> {
    let wanted = colors.get(tag)?;
    COLORS.into_iter().find(|c| c == wanted)
}

/// The colour of `tag`, and of those it holds in `all`, made `color` (`None`: taken away).
/// Each can be given another one after.
pub fn paint(colors: &mut Colors, tag: &str, color: Option<&str>, all: &[Folder]) {
    let held = all.iter().filter_map(|f| f.tag().filter(|t| inside(tag, t, f.sign).is_some()));
    for t in held.chain([tag]) { match color { Some(c) => { colors.insert(t.into(), c.into()); } None => { colors.remove(t); } } }
}

/// The colours after the tag `was`, with those it holds, became `now` or was deleted. `sign`:
/// see `Folder::sign`; `all`: the folders since; another account may still have that tag. Whether something changed.
pub fn follow(colors: &mut Colors, was: &str, now: Option<&str>, sign: Option<char>, all: &[Folder]) -> bool {
    let before = colors.clone();
    for (tag, color) in &before {
        let Some(new) = renamed(tag, was, now.unwrap_or(was), sign) else { continue };
        if !all.iter().any(|f| f.tag() == Some(tag)) { colors.remove(tag); }
        if now.is_some() { colors.insert(new, color.clone()); }
    }
    *colors != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::FolderKind;

    #[test]
    fn colours_follow_their_tags() {
        let start: Colors = [("A", "red"), ("A/B", "blue"), ("AB", "green"), ("Z", "red;x")].map(|(t, c)| (t.into(), c.into())).into();
        assert_eq!((color(&start, "A/B"), color(&start, "Z"), color(&start, "none")), (Some("blue"), None, None));
        let mut c = start.clone();
        assert!(follow(&mut c, "A", Some("X/A"), None, &[]));
        assert_eq!(c.keys().collect::<Vec<_>>(), ["AB", "X/A", "X/A/B", "Z"]);
        assert!(follow(&mut c, "AB", None, None, &[]) && !c.contains_key("AB") && !follow(&mut c, "none", None, None, &[]));
        // Another account still has it
        let other = Folder { account: "b".into(), name: "A".into(), label: "A".into(), kind: FolderKind::Other, unread: 0, sign: None };
        let mut c = start;
        follow(&mut c, "A", Some("N"), None, std::slice::from_ref(&other));
        assert_eq!((color(&c, "A"), color(&c, "N"), color(&c, "A/B")), (Some("red"), Some("red"), None));
        assert!(!follow(&mut c, "A", None, None, &[other]));
    }

    #[test]
    fn a_colour_goes_to_the_tags_inside() {
        let folder = |label: &str, sign| Folder { account: "a".into(), name: label.into(), label: label.into(), kind: FolderKind::guess(label, &[]), unread: 0, sign };
        // `A.B` is inside `A` only where the dot parts the names
        let all = ["A", "A/B", "A/B/C", "AB", "A.B"].map(|l| folder(l, Some('/')));
        let mut c: Colors = [("A/B", "blue"), ("AB", "green")].map(|(t, c)| (t.into(), c.into())).into();
        paint(&mut c, "A", Some("red"), &all);
        assert_eq!(c.iter().map(|(t, c)| format!("{t} {c}")).collect::<Vec<_>>(), ["A red", "A/B red", "A/B/C red", "AB green"]);
        paint(&mut c, "A/B", Some("cyan"), &all);
        assert_eq!((color(&c, "A"), color(&c, "A/B/C")), (Some("red"), Some("cyan")));
        paint(&mut c, "A", None, &all);
        assert_eq!(c.keys().collect::<Vec<_>>(), ["AB"]);
    }
}
