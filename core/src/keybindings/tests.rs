use super::*;

#[test]
fn presets_bind_only_known_actions_without_conflicts() {
    for preset in PRESETS {
        let kb = Keybindings::preset(preset);
        for place in Place::ALL {
            let known = place.actions();
            for (id, keys) in kb.tables.table(place) {
                assert!(known.contains(&id.as_str()), "{preset}: {id}");
                for k in keys { assert_eq!(&canonical(k), k, "{preset}"); }
            }
        }
        assert_eq!(kb.conflicts(), vec![], "{preset}");
    }
}

#[test]
fn every_preset_can_do_everything_on_mails() {
    for preset in PRESETS {
        let kb = Keybindings::preset(preset);
        for id in Place::App.actions().into_iter().chain(Place::Mail.actions()).chain(Place::Contacts.actions()).chain(Place::Compose.actions()) {
            assert!(!kb.of(id).is_empty(), "{preset}: {id}");
        }
    }
    assert!(Place::Vi.actions().iter().all(|id| !Keybindings::preset("vi").of(id).is_empty()));
    assert!(Keybindings::preset("nope").of("nope").is_empty());
}

#[test]
fn a_profile_holds_only_its_changes() {
    let file: ProfileFile = serde_yaml_ng::from_str("base: emacs\nmail:\n  reply: [alt+ctrl+r]\n  archive: []\n").unwrap();
    let kb = Keybindings::from_profile(&file);
    assert_eq!(kb.of("reply"), ["ctrl+alt+r"]);
    assert!(kb.of("archive").is_empty());
    assert_eq!(kb.of("send"), ["ctrl+c ctrl+c"]);
    let back = kb.to_profile();
    assert_eq!(back.changes.mail.len(), 2);
    assert!(back.changes.app.is_empty() && back.changes.editor.is_empty());
    assert_eq!(Keybindings::from_profile(&back), kb);
    assert!(serde_yaml_ng::to_string(&back).unwrap().starts_with("base: emacs\nmail:"));
}

#[test]
fn an_unknown_base_is_the_default_profile() {
    let kb = Keybindings::from_profile(&ProfileFile::default());
    assert_eq!(kb, Keybindings::default());
    assert_eq!(kb.base, "classic");
    assert!(Keybindings::preset("vi").is_vi() && !kb.is_vi());
}

#[test]
fn conflicts_are_found_within_a_place() {
    let mut kb = Keybindings::default();
    kb.tables.mail.insert("reply".into(), vec!["ctrl+n".into()]);
    kb.tables.mail.insert("forward".into(), vec!["a b".into()]);
    let found = kb.conflicts();
    assert!(found.contains(&("ctrl+n".into(), vec!["compose".into(), "reply".into()])));
    assert!(found.contains(&("a".into(), vec!["archive".into(), "forward".into()])));
}

#[test]
fn modifiers_in_one_order() {
    assert_eq!(canonical("alt+shift+<"), "shift+alt+<");
    assert_eq!(canonical("ctrl+c  shift++"), "ctrl+c shift++");
    assert_eq!(canonical("+"), "+");
}

#[test]
fn chords_followed() {
    let kb = Keybindings::preset("emacs");
    let action = |p, id: &str| Resolution::Action(p, id.into());
    let mut c = Chord::default();
    let places = Place::TOGETHER[1];
    assert_eq!(c.step(&kb, places, "ctrl+x"), Resolution::Pending("Ctrl+X".into()));
    assert!(c.pending());
    assert_eq!(c.step(&kb, places, "ctrl+s"), action(Place::Compose, "save_draft"));
    // Ctrl still held on the last key
    c.step(&kb, places, "ctrl+x");
    assert_eq!(c.step(&kb, places, "ctrl+o"), action(Place::App, "next_region"));
    c.step(&kb, places, "ctrl+x");
    assert_eq!(c.step(&kb, places, "q"), Resolution::Aborted);
    c.step(&kb, places, "ctrl+x");
    assert_eq!(c.step(&kb, places, "Escape"), Resolution::Aborted);
    assert_eq!(c.step(&kb, places, "n"), Resolution::None);
    assert_eq!(c.step(&kb, &[Place::Mail, Place::App], "n"), action(Place::Mail, "next_mail"));
}

#[test]
fn shortcuts_as_shown() {
    assert_eq!(display("ctrl+x ctrl+ArrowUp"), "Ctrl+X Ctrl+↑");
    assert_eq!(display("shift++"), "Shift++");
    assert_eq!(display("+"), "+");
    assert_eq!(display("alt+space F5"), "Alt+Space F5");
}

#[test]
fn a_shortcut_already_taken() {
    let mut kb = Keybindings::preset("classic");
    assert_eq!(kb.taken_by("search"), None);
    let used = kb.of("compose").to_vec();
    kb.tables.app.insert("search".into(), used);
    assert_eq!(kb.taken_by("search").as_deref(), Some("compose"));
}

#[test]
fn an_action_has_two_shortcuts_changed_apart() {
    let mut kb = Keybindings::default();
    kb.tables.app.insert("compose".into(), vec![]);
    for (slot, keys, all) in [(1, "F7", &["F7"][..]), (1, "F8", &["F7", "F8"]), (0, "F9", &["F9", "F8"]), (1, "F9", &["F9"]), (1, "", &["F9"]), (1, "F8", &["F9", "F8"]), (0, "", &["F8"]), (0, "", &[])] {
        kb.set_slot(Place::App, "compose", slot, keys);
        assert_eq!(kb.of("compose"), all, "{slot} {keys}");
    }
}
