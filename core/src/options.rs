//! The settings as a list to show and change, the same in the window and the
//! terminal. The label of an option is the text `option_<id>`.

use crate::i18n::LANGUAGES;
use crate::keybindings::PRESETS;
use crate::wire::ConfigFile;
use crate::{Format, Settings};

/// The themes built in.
pub const THEMES: &[&str] = &["metro", "day", "night", "paper", "fjord", "dracula", "contrast"];

/// How the value of an option is chosen.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Switch,
    /// One of these values.
    Choice(Vec<String>),
    Number,
    Text,
    /// A file, changed as text.
    File(ConfigFile),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Opt {
    pub id: &'static str,
    pub kind: Kind,
    pub value: String,
}

/// The names of the user's own files and browsers, offered beside what is built in.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Own { pub themes: Vec<String>, pub keybindings: Vec<String>, pub languages: Vec<String>, pub browsers: Vec<String> }

/// Every option, with its value in `s`.
pub fn all(s: &Settings, own: &Own) -> Vec<Opt> {
    let with = |built_in: &[&str], own: &[String]| Kind::Choice(built_in.iter().map(|b| b.to_string()).chain(own.iter().cloned()).collect());
    let formats = || Kind::Choice(Format::ALL.iter().map(|f| f.id().to_string()).collect());
    let languages: Vec<&str> = [""].into_iter().chain(LANGUAGES.iter().map(|(c, _)| *c)).collect();
    let switch = |on: bool| (Kind::Switch, on.to_string());
    let number = |n: u32| (Kind::Number, n.to_string());
    [
        ("language", (with(&languages, &own.languages), s.language.clone())),
        ("theme", (with(THEMES, &own.themes), s.theme.clone())),
        ("keybindings", (with(PRESETS, &own.keybindings), s.keybindings.clone())),
        ("font_size", number(s.font_size)),
        ("format", (formats(), s.format.id().into())),
        ("send_html", switch(s.send_html)),
        ("undo_send_seconds", number(s.undo_send_seconds)),
        ("line_numbers", switch(s.line_numbers)),
        ("conversations", switch(s.conversations)),
        ("tag_conversations", switch(s.tag_conversations)),
        ("unspam_conversations", switch(s.unspam_conversations)),
        ("collect_contacts", switch(s.collect_contacts)),
        ("contacts_by_label", switch(s.contacts_by_label)),
        ("beside", switch(s.beside)),
        ("mark_read", switch(s.mark_read)),
        ("remote_images", switch(s.remote_images)),
        ("image_senders", (Kind::Text, s.image_senders.join(", "))),
        ("browser", (with(&[""], &own.browsers), s.browser.clone())),
        ("link_feedback", switch(s.link_feedback)),
        ("notifications", switch(s.notifications)),
        ("sync_minutes", number(s.sync_minutes)),
        ("check_updates", switch(s.check_updates)),
        ("folder", (Kind::Text, s.folder.clone())),
        ("downloads", (Kind::Text, s.downloads.clone())),
        ("recent_days", number(s.recent_days)),
        ("recent_format", (formats(), s.recent_format.id().into())),
        ("inbox_phrases", (Kind::File(ConfigFile::InboxPhrases), "phrases/inbox.txt".into())),
        ("spam_phrases", (Kind::File(ConfigFile::SpamPhrases), "phrases/spam.txt".into())),
    ].into_iter().map(|(id, (kind, value))| Opt { id, kind, value }).collect()
}

/// The option `id` set to `value`; false when it can't be.
pub fn set(s: &mut Settings, id: &str, value: &str) -> bool {
    let value = value.trim();
    fn put<T>(place: &mut T, value: Option<T>) -> bool { value.map(|v| *place = v).is_some() }
    let text = || Some(value.to_string());
    let done = match id {
        "language" => put(&mut s.language, text()),
        "theme" => put(&mut s.theme, text().filter(|v| !v.is_empty())),
        "keybindings" => put(&mut s.keybindings, text().filter(|v| !v.is_empty())),
        "browser" => put(&mut s.browser, text()),
        "folder" => put(&mut s.folder, text()),
        "image_senders" => put(&mut s.image_senders, Some(value.split([',', ';', ' ']).filter(|a| !a.is_empty()).map(String::from).collect())),
        "downloads" => put(&mut s.downloads, text()),
        "format" => put(&mut s.format, Format::from_id(value)),
        "recent_format" => put(&mut s.recent_format, Format::from_id(value)),
        "font_size" => put(&mut s.font_size, value.parse().ok()),
        "undo_send_seconds" => put(&mut s.undo_send_seconds, value.parse().ok()),
        "sync_minutes" => put(&mut s.sync_minutes, value.parse().ok()),
        "recent_days" => put(&mut s.recent_days, value.parse().ok()),
        "send_html" => put(&mut s.send_html, value.parse().ok()),
        "line_numbers" => put(&mut s.line_numbers, value.parse().ok()),
        "conversations" => put(&mut s.conversations, value.parse().ok()),
        "tag_conversations" => put(&mut s.tag_conversations, value.parse().ok()),
        "unspam_conversations" => put(&mut s.unspam_conversations, value.parse().ok()),
        "collect_contacts" => put(&mut s.collect_contacts, value.parse().ok()),
        "contacts_by_label" => put(&mut s.contacts_by_label, value.parse().ok()),
        "beside" => put(&mut s.beside, value.parse().ok()),
        "mark_read" => put(&mut s.mark_read, value.parse().ok()),
        "remote_images" => put(&mut s.remote_images, value.parse().ok()),
        "link_feedback" => put(&mut s.link_feedback, value.parse().ok()),
        "notifications" => put(&mut s.notifications, value.parse().ok()),
        "check_updates" => put(&mut s.check_updates, value.parse().ok()),
        _ => false,
    };
    s.fit();
    done
}

/// The value after `o`'s, for a switch or a choice; `None` for one to type.
pub fn next(o: &Opt, forward: bool) -> Option<String> {
    match &o.kind {
        Kind::Switch => Some((o.value != "true").to_string()),
        Kind::Choice(values) => {
            let at = values.iter().position(|v| *v == o.value).unwrap_or(0);
            values.get((at + if forward { 1 } else { values.len() - 1 }) % values.len()).cloned()
        }
        Kind::Number | Kind::Text | Kind::File(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Texts;

    #[test]
    fn every_option_is_named_and_can_be_set_back() {
        let (mut s, texts) = (Settings::default(), Texts::default());
        for o in all(&s.clone(), &Own::default()) {
            let key = format!("option_{}", o.id);
            assert_ne!(texts.get(&key), key);
            if matches!(o.kind, Kind::File(_)) { continue; }
            let other = match o.kind { Kind::Number => "12".to_string(), Kind::Text => "/x".into(), _ => next(&o, true).unwrap() };
            assert!(set(&mut s, o.id, &other), "{}", o.id);
            let now = all(&s, &Own::default()).into_iter().find(|p| p.id == o.id).unwrap();
            assert_eq!(now.value, other, "{}", o.id);
            assert!(set(&mut s, o.id, &o.value));
        }
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn a_list_of_senders() {
        let mut s = Settings::default();
        assert!(set(&mut s, "image_senders", " a@x.org, b@x.org ;"));
        assert_eq!(s.image_senders, ["a@x.org", "b@x.org"]);
        assert!(set(&mut s, "image_senders", "") && s.image_senders.is_empty());
    }

    #[test]
    fn wrong_values_are_refused() {
        let mut s = Settings::default();
        for (id, value) in [("font_size", "big"), ("format", "word"), ("theme", " "), ("send_html", "yes"), ("nope", "1")] { assert!(!set(&mut s, id, value), "{id}"); }
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn choices_go_round_with_the_users_own() {
        let own = Own { themes: vec!["sea".into()], ..Own::default() };
        let theme = |s: &Settings| all(s, &own).into_iter().find(|o| o.id == "theme").unwrap();
        let mut s = Settings::default();
        set(&mut s, "theme", "sea");
        assert_eq!((next(&theme(&s), true).as_deref(), next(&theme(&Settings::default()), false).as_deref()), (Some("metro"), Some("sea")));
        let own = Own { browsers: vec!["Firefox".into()], ..Own::default() };
        let browser = all(&s, &own).into_iter().find(|o| o.id == "browser").unwrap();
        assert_eq!((browser.value.as_str(), next(&browser, true).as_deref()), ("", Some("Firefox")));
        assert_eq!(next(&Opt { id: "folder", kind: Kind::Text, value: String::new() }, true), None);
    }
}
