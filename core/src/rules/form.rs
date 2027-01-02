//! A rule as the settings show it: its line in the list, and the form that changes it, the
//! same in the window and in the terminal.

use crate::contact::label_field::{joined, labels};
use crate::i18n::Texts;
use super::line::Line;
use super::Rule;
use crate::wire::Action;

/// Where the mail goes, by the key of its text: one of them.
pub const LEAVES: [&str; 5] = ["rule_stays", "rule_archive", "rule_delete", "rule_spam", MOVE];
/// The one that needs the name of a folder.
pub const MOVE: &str = "rule_move";

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub name: String,
    /// One of them is enough; the empty ones are nothing.
    pub when: Vec<Line>,
    pub read: bool,
    pub star: bool,
    /// With commas between.
    pub tags: String,
    /// One of `LEAVES`.
    pub leaves: &'static str,
    pub folder: String,
    pub stop: bool,
    pub enabled: bool,
    /// What the rule did, in the order it is written.
    pub was: Vec<Action>,
}

impl Form {
    /// The form of `rule`, or of a new one.
    pub fn new(rule: Option<&Rule>) -> Self {
        let acts = rule.map(|r| r.acts.clone()).unwrap_or_default();
        let tags: Vec<String> = acts.iter().filter_map(|a| match a { Action::Tag(name, _) => Some(name.clone()), _ => None }).collect();
        // The one that is followed, when several are written
        let leaves = acts.iter().find(|a| **a == Action::Delete).or_else(|| acts.iter().find(|a| a.takes_away()));
        let (leaves, folder) = match leaves {
            Some(Action::Archive) => (LEAVES[1], ""), Some(Action::Delete) => (LEAVES[2], ""), Some(Action::Spam) => (LEAVES[3], ""),
            Some(Action::Move(name)) => (MOVE, name.as_str()), _ => (LEAVES[0], ""),
        };
        Self {
            name: rule.map(|r| r.name.clone()).unwrap_or_default(), when: rule.map(|r| r.when.iter().map(|w| Line::read(w)).collect()).unwrap_or_default(),
            read: acts.contains(&Action::Seen(true)), star: acts.contains(&Action::Star(true)), tags: joined(&tags), leaves, folder: folder.into(),
            stop: rule.is_some_and(|r| r.stop), enabled: rule.is_none_or(|r| r.enabled), was: acts,
        }
    }

    /// The rule it makes; else the key of what is wrong, and a detail.
    pub fn rule(&self, texts: &Texts) -> Result<Rule, (&'static str, String)> {
        let when = self.when.iter().map(|w| w.search(texts)).filter(|w| w.as_ref().map_or(true, |w| !w.is_empty())).collect::<Result<Vec<_>, _>>()?;
        if when.is_empty() { return Err(("error_rule_when", String::new())); }
        let folder = self.folder.trim();
        let leaves = match self.leaves {
            "rule_archive" => Some(Action::Archive), "rule_delete" => Some(Action::Delete), "rule_spam" => Some(Action::Spam),
            MOVE if folder.is_empty() => return Err(("error_rule_folder", String::new())),
            MOVE => Some(Action::Move(folder.into())),
            _ => None,
        };
        let tags = labels(&self.tags).into_iter().map(|t| Action::Tag(t, true));
        let mut acts: Vec<Action> = tags.chain(self.read.then_some(Action::Seen(true))).chain(self.star.then_some(Action::Star(true))).chain(leaves).collect();
        if acts.is_empty() { return Err(("error_rule_do", String::new())); }
        acts.sort_by_key(|a| self.was.iter().position(|w| w == a).unwrap_or(self.was.len()));
        Ok(Rule { name: self.name.trim().into(), when, acts, stop: self.stop, enabled: self.enabled })
    }
}

/// What tells a rule in the list: its name, and what it does to which mails.
pub fn summary(texts: &Texts, rule: &Rule) -> (String, String) {
    let when = rule.when.join(&format!(" {} ", texts.get("rule_or")));
    let named = |key: &str, name: &str| format!("{} {name}", texts.get(key));
    let acts: Vec<String> = rule.acts.iter().map(|a| match a {
        Action::Seen(_) => texts.get("rule_read").into(), Action::Star(_) => texts.get("rule_star").into(),
        Action::Archive => texts.get("rule_archive").into(), Action::Delete => texts.get("rule_delete").into(), Action::Spam => texts.get("rule_spam").into(),
        Action::Tag(name, _) => named("rule_tag", name), Action::Move(name) => named(MOVE, name),
        _ => String::new(),
    }).collect();
    (if rule.name.is_empty() { texts.get("rule_unnamed").into() } else { rule.name.clone() }, format!("{when} → {}", acts.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::read;

    #[test]
    fn as_it_was_when_nothing_changes() {
        for text in ["- when: [a, de:b]\n  do: [read, tag: 'x, y', star, tag: z]\n  stop: true", "- name: N\n  when: a\n  do: archive\n  enabled: false", "- when: a\n  do: delete", "- when: objet:/^\\[SPAM\\]/\n  do: delete", "- when: a\n  do: spam", "- when: a\n  do: [move: To read, read]"] {
            let rule = read(text).unwrap().remove(0);
            assert_eq!(Form::new(Some(&rule)).rule(&Texts::default()), Ok(rule), "{text}");
        }
        // Only the one followed is left
        assert_eq!(Form::new(read("- when: a\n  do: [archive, delete]").unwrap().first()).rule(&Texts::default()).unwrap().acts, [Action::Delete]);
    }

    #[test]
    fn what_is_missing_is_told() {
        let wrong = |f: &Form| f.rule(&Texts::default()).unwrap_err();
        let mut f = Form::new(None);
        assert_eq!(wrong(&f).0, "error_rule_when");
        f.when = vec![Line::default(), Line::read("form:paul")];
        assert_eq!(wrong(&f), ("error_rule_search", "form:paul".into()));
        f.when[1] = Line::read("de:paul");
        assert_eq!(wrong(&f).0, "error_rule_do");
        f.leaves = MOVE;
        assert_eq!(wrong(&f).0, "error_rule_folder");
        f.folder = " Work ".into();
        f.tags = "a, ,b".into();
        let rule = f.rule(&Texts::default()).unwrap();
        assert_eq!((rule.when, rule.acts, rule.enabled), (vec!["de:paul".to_string()], vec![Action::Tag("a".into(), true), Action::Tag("b".into(), true), Action::Move("Work".into())], true));
        for key in ["error_rule_when", "error_rule_search", "error_rule_do", "error_rule_folder"].into_iter().chain(LEAVES) { assert_ne!(Texts::default().get(key), key); }
    }

    #[test]
    fn told_in_a_line() {
        let all = read("- name: Bills\n  when: [from:edf, x]\n  do: [tag: Bills, read, star, move: Old]\n- when: y\n  do: [archive, delete, spam]").unwrap();
        let told = |i: usize| summary(&Texts::built_in("en"), &all[i]);
        assert_eq!(told(0), ("Bills".into(), "from:edf or x → tag Bills, mark as read, star, move to Old".into()));
        assert_eq!(told(1), ("Unnamed rule".into(), "y → archive, put in the trash, spam".into()));
    }
}
