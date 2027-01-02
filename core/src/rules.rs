//! The rules that sort the mails received (`rules.yaml`): which mails, asked as in the
//! search, and what is done to them.

use crate::mail::FolderKind;
use crate::query::Query;
use crate::wire::Action;
use serde::de::{Deserialize, Deserializer, Error};
use serde::{ser, Serializer};
use serde_yaml_ng::{value, with::singleton_map, Value};

mod file;
mod form;
mod line;

pub use file::{change, Change};
pub use form::{summary, Form, LEAVES, MOVE};
pub use line::{Line, MODES, PLACES, WHOLE};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// For the user alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Searches, all understood: a mail that one of them finds follows the rule.
    #[serde(deserialize_with = "searches")]
    pub when: Vec<String>,
    /// A folder to move to is given by the name it shows, not the one of the server.
    #[serde(rename = "do", deserialize_with = "actions", serialize_with = "written")]
    pub acts: Vec<Action>,
    /// The next rules are not for the mails of this one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop: bool,
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub enabled: bool,
}

fn yes() -> bool { true }

/// What a rule does, as it is written.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Do { Read, Star, Archive, Delete, Spam, Tag(String), Move(String) }

/// The rules of the file `text`; what is wrong with it.
pub fn read(text: &str) -> Result<Vec<Rule>, String> {
    // Only comments: no rule
    serde_yaml_ng::from_str::<Option<Vec<Rule>>>(text).map(Option::unwrap_or_default).map_err(|e| e.to_string())
}

/// One thing alone, or a list.
fn list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Value>, D::Error> {
    Ok(match Value::deserialize(d)? { Value::Sequence(all) => all, one => vec![one] })
}

fn searches<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    list(d)?.into_iter().map(|v| {
        let text = String::deserialize(v).map_err(D::Error::custom)?;
        Query::strict(&text).map_err(D::Error::custom)?;
        Ok(text)
    }).collect()
}

fn written<S: Serializer>(acts: &[Action], s: S) -> Result<S::Ok, S::Error> {
    let all: Result<Vec<Value>, _> = acts.iter().filter_map(|a| Some(match a {
        Action::Seen(true) => Do::Read,
        Action::Star(true) => Do::Star,
        Action::Archive => Do::Archive,
        Action::Delete => Do::Delete,
        Action::Spam => Do::Spam,
        Action::Tag(name, true) => Do::Tag(name.clone()),
        Action::Move(name) => Do::Move(name.clone()),
        // No rule does anything else
        _ => return None,
    })).map(|d| singleton_map::serialize(&d, value::Serializer)).collect();
    s.collect_seq(all.map_err(ser::Error::custom)?)
}

fn actions<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Action>, D::Error> {
    let named = |name: String| if name.trim().is_empty() { Err(D::Error::custom("\"\"")) } else { Ok(name.trim().to_string()) };
    list(d)?.into_iter().map(|v| Ok(match singleton_map::deserialize(v).map_err(D::Error::custom)? {
        Do::Read => Action::Seen(true),
        Do::Star => Action::Star(true),
        Do::Archive => Action::Archive,
        Do::Delete => Action::Delete,
        Do::Spam => Action::Spam,
        Do::Tag(name) => Action::Tag(named(name)?, true),
        Do::Move(name) => Action::Move(named(name)?),
    })).collect()
}

/// What `rules` do to a mail, `follows` telling whether it follows the one of this number.
/// It leaves its folder once, at the end: to the trash if a rule says so, else as the first one says.
pub fn plan(rules: &[Rule], follows: impl Fn(usize) -> bool) -> Vec<Action> {
    let (mut acts, mut leaves): (Vec<Action>, Option<Action>) = (vec![], None);
    for (_, rule) in rules.iter().enumerate().filter(|(i, r)| r.enabled && follows(*i)) {
        for act in &rule.acts {
            if *act == Action::Delete || act.takes_away() && leaves.is_none() { leaves = Some(act.clone()); }
            else if !act.takes_away() && !acts.contains(act) { acts.push(act.clone()); }
        }
        if rule.stop { break; }
    }
    acts.extend(leaves);
    acts
}

/// Whether the rules can be applied to the mails of a folder of this kind.
pub fn sorts(kind: FolderKind) -> bool { matches!(kind, FolderKind::Inbox | FolderKind::Archive) }

/// The key of the text that says the rules were for `count` mails.
pub fn applied(count: usize) -> &'static str { match count { 0 => "rules_applied_none", 1 => "rules_applied_one", _ => "rules_applied_many" } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Texts;

    fn tag(name: &str) -> Action { Action::Tag(name.into(), true) }

    #[test]
    fn read_from_their_file() {
        let rules = read("- name: Bills # a comment\n  when: [de:edf objet:facture, 'de:free pj:oui']\n  do: [tag: Bills, read]\n  stop: true\n- when: -de:ann\n  do: archive\n  enabled: false\n- when: x\n  do:\n  - move: Clients/Été\n  - star").unwrap();
        assert_eq!((rules[0].name.as_str(), rules[0].when.len(), rules[0].enabled, rules[0].stop), ("Bills", 2, true, true));
        assert_eq!(rules[0].acts, [tag("Bills"), Action::Seen(true)]);
        assert_eq!((rules[1].acts.as_slice(), rules[1].enabled, rules[1].stop), ([Action::Archive].as_slice(), false, false));
        assert_eq!(rules[2].acts, [Action::Move("Clients/Été".into()), Action::Star(true)]);
        for nothing in ["", "# one\n", "[]"] { assert_eq!(read(nothing), Ok(vec![])); }
    }

    #[test]
    fn mistakes_are_told() {
        for (wrong, told) in [("- when: -form:paul\n  do: delete", "form:paul"), ("- do: delete", "when"), ("- when: x", "do"), ("- when: x\n  do: burn", "burn"), ("- when: x\n  do: {tag: ' '}", "\"\""),
            ("- when: x\n  do: read\n  stpo: true", "stpo"), ("- when:\n  do: read", "string"), ("- when: {de: x}\n  do: read", "string"), ("rules", "sequence"), ("- [", "line")] {
            let said = read(wrong).unwrap_err();
            assert!(said.contains(told), "{wrong}: {said}");
        }
    }

    #[test]
    fn the_rules_of_a_new_file_are_examples() {
        for code in ["en", "fr"] {
            let text = Texts::built_in(code).get("rules_template").to_string();
            assert_eq!(read(&text), Ok(vec![]), "{code}");
            // Those after the explanations are right once they are no longer comments
            let examples: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("#- ").map(|_| &l[1..]).or_else(|| l.strip_prefix("#  ").map(|_| &l[1..]))).collect();
            assert_eq!(read(&examples.join("\n")).unwrap().len(), 2, "{code}");
        }
    }

    #[test]
    fn what_is_done_to_a_mail() {
        let rules = read("- when: a\n  do: [{tag: A}, {move: M}]\n- when: b\n  do: [read, {tag: A}, archive]\n  stop: true\n- when: c\n  do: [star, delete]\n- when: d\n  do: star\n  enabled: false").unwrap();
        let of = |ones: &[usize]| plan(&rules, |i| ones.contains(&i));
        assert_eq!(of(&[]), []);
        assert_eq!(of(&[3]), []);
        // It leaves once, as the first says, and the next rules are stopped
        assert_eq!(of(&[0, 1, 2]), [tag("A"), Action::Seen(true), Action::Move("M".into())]);
        assert_eq!(of(&[0, 2]), [tag("A"), Action::Star(true), Action::Delete]);
        for n in 0..3 { assert_ne!(Texts::default().get(applied(n)), applied(n)); }
    }
}
