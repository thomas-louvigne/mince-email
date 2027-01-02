//! The rules in the terminal: their tab of the settings, which changes `rules.yaml`.

use super::input::{self, Fields, Input};
use super::settings::{Over, Panel};
use super::state::App;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use mince_core::i18n::Texts;
use mince_core::rules::{self, Change, Form, Line, Rule, LEAVES, MODES, PLACES, WHOLE};
use mince_core::query::Verdict;
use mince_core::wire::ConfigFile;

/// Where a search looks: the first one, then the others. How it does and its text follow.
const WHERE: [&str; 2] = ["rule_when", "rule_or_when"];
const ON: [&str; 2] = ["no", "yes"];

/// A rule changed, or a new one. A choice holds the key of its text.
#[derive(Clone)]
pub struct RuleForm {
    at: Option<usize>,
    /// The file when it was opened: changed since, nothing is kept.
    text: String,
    form: Form,
    pub fields: Fields,
}

impl RuleForm {
    fn new(text: String, rule: Option<(usize, &Rule)>) -> Self {
        let form = Form::new(rule.map(|(_, r)| r));
        let on = |on: bool| ON[usize::from(on)];
        let lines: Vec<Line> = form.when.iter().cloned().chain([Line::default()]).collect();
        let when = lines.iter().enumerate().flat_map(|(i, l)| [(WHERE[i.min(1)], l.place), ("line_mode", MODES[usize::from(l.regex)]), ("line_text", l.text.as_str())]);
        let rest = [("rule_tags", form.tags.as_str()), ("rule_read", on(form.read)), ("rule_star", on(form.star)), ("rule_leaves", form.leaves), ("rule_folder", &form.folder), ("rule_stop", on(form.stop)), ("rule_enabled", on(form.enabled))];
        let fields: Vec<_> = std::iter::once(("rule_name", form.name.as_str())).chain(when).chain(rest).collect();
        Self { at: rule.map(|(at, _)| at), text, fields: Fields::new(&fields), form }
    }

    /// The searches as they are filled.
    fn lines(&self) -> Vec<Line> {
        let value = |i: usize| self.fields.value(i);
        let starts = (0..self.fields.list.len()).filter(|&i| WHERE.contains(&self.fields.list[i].0));
        starts.enumerate().map(|(n, i)| Line {
            place: PLACES.into_iter().find(|p| *p == value(i)).unwrap_or(PLACES[0]), regex: value(i + 1) == MODES[1], text: value(i + 2),
            was: self.form.when.get(n).map(|l| l.was.clone()).unwrap_or_default(),
        }).collect()
    }

    /// What is said of the search of the cursor, and the key of its help.
    pub fn judged(&self, texts: &Texts) -> Option<(Option<Verdict>, &'static str)> {
        // The name is before them
        let line = self.lines().into_iter().nth(self.fields.at.checked_sub(1)? / 3)?;
        Some((line.judged(texts), if line.place == WHOLE { "search_help" } else if line.regex { "regex_example" } else { "line_stars_help" }))
    }

    /// What the field `key` may hold, when it is a choice.
    fn choices(key: &str) -> Option<&'static [&'static str]> {
        match key { "rule_leaves" => Some(&LEAVES), "line_mode" => Some(&MODES), "rule_when" | "rule_or_when" => Some(&PLACES), "rule_read" | "rule_star" | "rule_stop" | "rule_enabled" => Some(&ON), _ => None }
    }

    pub fn paste(&mut self, text: &str) {
        if Self::choices(self.fields.list[self.fields.at].0).is_none() { self.fields.paste(text); self.one_more(); }
    }

    fn key(&mut self, key: &KeyEvent) {
        if self.fields.step(key) { return; }
        let (name, field) = &mut self.fields.list[self.fields.at];
        match Self::choices(name) {
            Some(all) => {
                let step = match key.code { KeyCode::Char(' ') | KeyCode::Right => 1, KeyCode::Left => all.len() - 1, _ => return };
                let here = all.iter().position(|c| *c == field.value()).unwrap_or(0);
                let chosen = all[(here + step) % all.len()];
                // The same search in the other mode
                if *name == "line_mode" {
                    let at = self.fields.at;
                    let text = self.lines().get((at - 1) / 3).map(|l| l.turned(chosen == MODES[1])).unwrap_or_default();
                    self.fields.list[at + 1].1 = Input::from(text);
                }
                self.fields.list[self.fields.at].1 = Input::from(chosen);
            }
            None => { input::press(field, key); self.one_more(); }
        }
    }

    /// Always an empty line for another search.
    fn one_more(&mut self) {
        let last = self.fields.list.iter().rposition(|(k, _)| *k == "line_text").unwrap_or(0);
        if !self.fields.list[last].1.value().is_empty() {
            self.fields.list.splice(last + 1..last + 1, [(WHERE[1], Input::from(PLACES[0])), ("line_mode", Input::from(MODES[0])), ("line_text", Input::default())]);
        }
    }

    /// The form as it is filled.
    fn read(&self) -> Form {
        let value = |key: &str| self.fields.list.iter().find(|(k, _)| *k == key).map(|(_, f)| f.value().to_string()).unwrap_or_default();
        let on = |key: &str| value(key) == ON[1];
        Form {
            name: value("rule_name"), when: self.lines(),
            tags: value("rule_tags"), read: on("rule_read"), star: on("rule_star"), leaves: LEAVES.into_iter().find(|l| *l == value("rule_leaves")).unwrap_or(LEAVES[0]),
            folder: value("rule_folder"), stop: on("rule_stop"), enabled: on("rule_enabled"), ..self.form.clone()
        }
    }
}

impl App {
    /// The text of their file, and the rules there; else what is wrong with it.
    fn rules(&self) -> (String, Result<Vec<Rule>, String>) {
        let text = self.engine.read_file(ConfigFile::Rules, "").map(|(_, text)| text).unwrap_or_default();
        let rules = rules::read(&text);
        (text, rules)
    }

    /// What is wrong with their file.
    pub fn rules_wrong(&self) -> Option<String> { self.rules().1.err().map(|e| self.texts.with("rules_wrong", &[("detail", &e)])) }

    pub fn rule_lines(&self) -> Vec<(String, String)> {
        let Ok(all) = self.rules().1 else { return vec![] };
        if all.is_empty() { return vec![(self.t("rules_none"), String::new())]; }
        all.iter().map(|r| {
            let (name, does) = rules::summary(&self.texts, r);
            (format!("{} {name}", if r.enabled { "✓" } else { " " }), does)
        }).collect()
    }

    pub fn rules_key(&mut self, panel: &mut Panel, key: &KeyEvent) {
        let (text, Ok(all)) = self.rules() else { return };
        let here = all.get(panel.at);
        let moves = key.modifiers.contains(KeyModifiers::SHIFT);
        match (key.code, here) {
            (KeyCode::Char('a'), _) => panel.over = Some(Over::Rule(RuleForm::new(text, None))),
            (KeyCode::Enter, Some(r)) => panel.over = Some(Over::Rule(RuleForm::new(text, Some((panel.at, r))))),
            (KeyCode::Char(' '), Some(r)) => { self.change_rules(&text, &Change::Set(panel.at, Rule { enabled: !r.enabled, ..r.clone() })); }
            (KeyCode::Up, Some(_)) if moves && panel.at > 0 => if self.change_rules(&text, &Change::Up(panel.at)) { panel.at -= 1; },
            (KeyCode::Down, Some(_)) if moves && panel.at + 1 < all.len() => if self.change_rules(&text, &Change::Up(panel.at + 1)) { panel.at += 1; },
            (KeyCode::Delete, Some(r)) => panel.over = Some(Over::RuleGone(text, self.texts.with("rule_delete_again", &[("name", &rules::summary(&self.texts, r).0)]))),
            _ => {}
        }
    }

    pub fn delete_rule(&mut self, panel: &mut Panel, text: &str) {
        if self.change_rules(text, &Change::Remove(panel.at)) { panel.at = panel.at.saturating_sub(1); }
    }

    /// The file, that held `text`, changed; what is wrong is told.
    fn change_rules(&mut self, text: &str, change: &Change) -> bool {
        match rules::change(text, change) {
            Ok(new) => { let saved = self.engine.save_file(ConfigFile::Rules, text, &new); self.ok(saved).is_some() }
            Err(e) => { self.error_text("rules_wrong", &e); false }
        }
    }

    /// A key in the form; it stays when it is refused.
    pub fn rule_key(&mut self, mut form: RuleForm, key: &KeyEvent) -> Option<RuleForm> {
        if key.code == KeyCode::Esc { return None; }
        if key.code != KeyCode::Enter || !form.fields.on_last() { form.key(key); return Some(form); }
        let rule = match form.read().rule(&self.texts) { Ok(r) => r, Err((key, detail)) => { self.error_text(key, &detail); return Some(form); } };
        let change = match form.at { Some(at) => Change::Set(at, rule), None => Change::Add(rule) };
        if !self.change_rules(&form.text, &change) { return Some(form); }
        self.say("rule_saved");
        None
    }

    /// The fields of the form as they are read.
    pub fn rule_fields(&self, form: &RuleForm) -> Vec<(String, Input)> {
        let capital = |t: String| { let mut c = t.chars(); c.next().map(|a| a.to_uppercase().chain(c).collect()).unwrap_or_default() };
        form.fields.list.iter().map(|(key, value)| (capital(self.t(key)), if RuleForm::choices(key).is_some() { Input::from(self.t(value.value())) } else { value.clone() })).collect()
    }
}
