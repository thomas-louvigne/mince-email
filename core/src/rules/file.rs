//! `rules.yaml` changed from the settings. It is the user's text: the comments and the
//! lines of what does not change stay as they were written.

use super::{read, Rule};

pub enum Change {
    Add(Rule),
    Set(usize, Rule),
    Remove(usize),
    /// Before the one above it.
    Up(usize),
}

/// The lines of a rule, with the comment right above it, and what follows up to the next one.
#[derive(Default)]
struct Part { above: Vec<String>, body: Vec<String>, after: Vec<String> }

/// `text` with the change; what is wrong with it, or with the rule.
pub fn change(text: &str, change: &Change) -> Result<String, String> {
    let was = read(text)?;
    let mut rules = was.clone();
    match change {
        Change::Add(r) => rules.push(r.clone()),
        Change::Set(at, r) if *at < rules.len() => rules[*at] = r.clone(),
        Change::Remove(at) if *at < rules.len() => { rules.remove(*at); }
        Change::Up(at) if (1..rules.len()).contains(at) => rules.swap(at - 1, *at),
        _ => return Ok(text.into()),
    }
    let (head, parts, column) = cut(text);
    let by_lines = (parts.len() == was.len()).then(|| [true, false].map(|finely| changed(text, change, &was, finely)));
    // The last way out, for a file written otherwise than one rule after the other: all of it again
    let again = || joined(head.iter().filter(|l| is_note(l)).cloned().chain(if rules.is_empty() { vec![] } else { yaml(&rules, column) }));
    let mut wrong = None;
    for text in by_lines.into_iter().flatten().chain([again()]) {
        match read(&text) { Ok(all) if all == rules => return Ok(text), Ok(_) => {} Err(e) => wrong = Some(e) }
    }
    Err(wrong.unwrap_or_default())
}

/// The lines changed; `finely`: only those of the keys that change in the rule.
fn changed(text: &str, change: &Change, was: &[Rule], finely: bool) -> String {
    let (mut head, mut parts, column) = cut(text);
    match change {
        Change::Add(rule) => {
            let last = parts.last().map_or(&head, |p| if p.after.is_empty() { &p.body } else { &p.after }).last();
            // What was said before is not about this rule
            let above = if last.is_some_and(|l| is_note(l) && !l.trim().is_empty()) { vec![String::new()] } else { vec![] };
            parts.push(Part { above, body: yaml(std::slice::from_ref(rule), column), after: vec![] });
        }
        Change::Set(at, rule) => {
            let whole = || yaml(std::slice::from_ref(rule), column);
            parts[*at].body = finely.then(|| keys_changed(&parts[*at].body, &was[*at], rule, column)).flatten().unwrap_or_else(whole);
        }
        Change::Remove(at) => {
            let gone = parts.remove(*at);
            if gone.after.iter().any(|l| !l.trim().is_empty()) {
                if *at == 0 { &mut head } else { &mut parts[at - 1].after }.extend(gone.after);
            }
        }
        Change::Up(at) => {
            parts.swap(at - 1, *at);
            let (a, b) = parts.split_at_mut(*at);
            std::mem::swap(&mut a[at - 1].after, &mut b[0].after);
        }
    }
    joined(head.into_iter().chain(parts.into_iter().flat_map(|p| [p.above, p.body, p.after].concat())))
}

fn joined(lines: impl Iterator<Item = String>) -> String { lines.map(|l| l + "\n").collect() }

/// A comment, or nothing; the start of a document too.
fn is_note(line: &str) -> bool { let l = line.trim(); l.is_empty() || l.starts_with('#') || l == "---" }

fn indent(line: &str) -> usize { line.len() - line.trim_start_matches(' ').len() }

/// What is before the rules, each rule, and the column of their dashes.
fn cut(text: &str) -> (Vec<String>, Vec<Part>, usize) {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let is_item = |l: &String| { let l = l.trim_start_matches(' '); l == "-" || l.starts_with("- ") };
    let Some(column) = lines.iter().find(|l| !is_note(l)).filter(|l| is_item(l)).map(|l| indent(l)) else { return (lines, vec![], 0) };
    let starts: Vec<usize> = (0..lines.len()).filter(|&i| is_item(&lines[i]) && indent(&lines[i]) == column).collect();
    let mut parts: Vec<Part> = vec![];
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(lines.len());
        // A comment further in than the dash is one of the rule
        let body = (start..end).rev().find(|&i| !is_note(&lines[i]) || (indent(&lines[i]) > column && !lines[i].trim().is_empty())).map_or(start, |i| i + 1);
        // The comments above the first rule may be about the whole file: they stay
        let above = parts.last_mut().map(|p| comment_at_end(&mut p.after)).unwrap_or_default();
        parts.push(Part { above, body: lines[start..body].to_vec(), after: lines[body..end].to_vec() });
    }
    (lines[..starts[0]].to_vec(), parts, column)
}

/// The comment right above the next rule, taken out of the lines between the two.
fn comment_at_end(between: &mut Vec<String>) -> Vec<String> {
    between.split_off(between.iter().rposition(|l| l.trim().is_empty()).map_or(0, |i| i + 1))
}

/// The lines of `rules`, their dashes in `column`.
fn yaml(rules: &[Rule], column: usize) -> Vec<String> {
    serde_yaml_ng::to_string(rules).unwrap_or_default().lines().map(|l| format!("{}{l}", " ".repeat(column))).collect()
}

/// Each key of a rule with its lines, the dash being gone; none when it is written otherwise.
fn keys(body: &[String], column: usize) -> Option<Vec<(String, Vec<String>)>> {
    let mut lines = body.to_vec();
    lines.first_mut()?.replace_range(column..=column, " ");
    let at = indent(&lines[0]);
    let mut all: Vec<(String, Vec<String>)> = vec![];
    for l in lines {
        let key = l.split_once(':').map(|(key, _)| key.trim().to_string()).filter(|_| indent(&l) == at && !is_note(&l) && !l.trim_start().starts_with("- "));
        match key { Some(key) => all.push((key, vec![l])), None => all.last_mut()?.1.push(l) }
    }
    Some(all)
}

/// The lines of a rule, `old` made `new`: the keys that hold the same keep theirs.
fn keys_changed(body: &[String], old: &Rule, new: &Rule, column: usize) -> Option<Vec<String>> {
    let written = keys(body, column)?;
    let deeper = " ".repeat(indent(&written.first()?.1[0]).checked_sub(column + 2)?);
    let of = |r: &Rule| keys(&yaml(std::slice::from_ref(r), column), column).unwrap_or_default();
    let (old, new) = (of(old), of(new));
    let lines = |all: &[(String, Vec<String>)], key: &str| all.iter().find(|(k, _)| k == key).map(|(_, l)| l.iter().map(|l| format!("{deeper}{l}")).collect::<Vec<_>>());
    let mut all: Vec<Vec<String>> = written.iter().map(|(key, was)| {
        let (before, now) = (lines(&old, key), lines(&new, key));
        if before == now { return was.clone(); }
        now.unwrap_or_default().into_iter().chain(was.iter().filter(|l| l.trim_start().starts_with('#')).cloned()).collect()
    }).collect();
    for (key, _) in new.iter().filter(|(k, _)| !written.iter().any(|(w, _)| w == k)) {
        let at = if key == "name" { 0 } else { all.len() };
        all.insert(at, lines(&new, key)?);
    }
    let mut all = all.concat();
    all.first_mut().filter(|l| indent(l) > column)?.replace_range(column..=column, "-");
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::Action;

    const FILE: &str = "# Mine\n\n# About bills\n- name: Bills # the big ones\n  when: [de:edf, 'de:free pj:oui']\n  # both\n  do: [tag: Bills, read]\n\n# The letters\n- when: unsubscribe\n  do:\n  - move: To read\n  stop: true\n# the end\n";

    fn rules() -> Vec<Rule> { read(FILE).unwrap() }
    fn done(c: Change) -> String { change(FILE, &c).unwrap() }

    #[test]
    fn only_what_changes_is_written_again() {
        let set = |at: usize, f: fn(&mut Rule)| { let mut r = rules()[at].clone(); f(&mut r); done(Change::Set(at, r)) };
        assert_eq!(set(0, |_| ()), FILE);
        assert_eq!(set(0, |r| r.enabled = false), FILE.replace("read]\n", "read]\n  enabled: false\n"));
        assert_eq!(set(0, |r| r.when.truncate(1)), FILE.replace("  when: [de:edf, 'de:free pj:oui']\n", "  when:\n  - de:edf\n"));
        assert_eq!(set(0, |r| r.name = "B: c".into()), FILE.replace("Bills # the big ones", "'B: c'"));
        assert_eq!(set(1, |r| { r.stop = false; r.name = "Letters".into(); }), FILE.replace("- when: uns", "- name: Letters\n  when: uns").replace("  stop: true\n", ""));
        // The first key gone, the next one takes the dash
        assert_eq!(set(0, |r| r.name = String::new()), FILE.replace("- name: Bills # the big ones\n  when", "- when"));
    }

    #[test]
    fn added_moved_and_removed() {
        let new = Rule { name: String::new(), when: vec!["-de:ann".into()], acts: vec![Action::Archive, Action::Tag("a, b".into(), true)], stop: false, enabled: true };
        let lines = "- when:\n  - -de:ann\n  do:\n  - archive\n  - tag: a, b\n";
        assert_eq!(done(Change::Add(new.clone())), format!("{FILE}\n{lines}"));
        assert_eq!(change("", &Change::Add(new.clone())).unwrap(), lines);
        assert_eq!(change("# Help", &Change::Add(new)).unwrap(), format!("# Help\n\n{lines}"));
        // The comment of a rule goes with it
        let letters = "# The letters\n- when: unsubscribe\n  do:\n  - move: To read\n  stop: true\n";
        assert_eq!(done(Change::Remove(1)), FILE.replace(letters, ""));
        assert_eq!(done(Change::Remove(0)), format!("# Mine\n\n# About bills\n{letters}# the end\n"));
        let up = done(Change::Up(1));
        assert!(up.starts_with(&format!("# Mine\n\n# About bills\n{letters}\n- name: Bills # the big ones\n")) && up.ends_with("# both\n  do: [tag: Bills, read]\n# the end\n"), "{up}");
        for nothing in [Change::Up(0), Change::Up(2), Change::Remove(2), Change::Set(2, rules()[0].clone())] { assert_eq!(done(nothing), FILE); }
    }

    #[test]
    fn written_in_other_ways() {
        // (the file, its rules once the first one sleeps)
        for text in ["[{when: x, do: read}, {when: y, do: star}]", "- {when: x, do: read}\n- when: y\n  do: star", "---\n  -   when: |-\n        x\n\n      do: read\n  -\n    when: y\n    do: star\n", "- \"when\": x\n  do: read\n- when: y\n  do: star\r\n", "- when:\n  - x\n  do:\n  - read\n- when: y\n  do: star"] {
            let mut rules = read(text).unwrap();
            assert_eq!(rules.len(), 2, "{text}");
            rules[0].enabled = false;
            let now = change(text, &Change::Set(0, rules[0].clone())).unwrap();
            assert_eq!(read(&now).unwrap(), rules, "{now}");
            let now = change(text, &Change::Remove(0)).unwrap();
            assert_eq!(read(&now).unwrap(), rules[1..], "{now}");
            assert_eq!(read(&change(&now, &Change::Remove(0)).unwrap()).unwrap(), []);
        }
    }

    #[test]
    fn a_wrong_rule_changes_nothing() {
        let wrong = Rule { when: vec!["form:paul".into()], ..rules()[0].clone() };
        assert!(change(FILE, &Change::Add(wrong)).unwrap_err().contains("form:paul"));
        assert!(change("- [", &Change::Remove(0)).is_err());
    }
}
