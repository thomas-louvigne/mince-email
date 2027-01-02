//! The rules changed in their tab, and the line of the search.

use super::*;
use mince_core::wire::ConfigFile;

/// The settings on the tab of the rules, whose file holds `text`.
fn rules(text: &str) -> Bench {
    let mut b = bench();
    std::fs::write(b.dir.path().join("Mails/rules.yaml"), text).unwrap();
    b.app.open_settings();
    b.press("shift+Tab");
    b
}

fn file(b: &Bench) -> String { b.app.engine.read_file(ConfigFile::Rules, "").unwrap().1 }

#[test]
fn a_rule_made_then_changed() {
    let mut b = rules("# Mine\n");
    b.sees(&["No rule yet."]);
    for key in ["Enter", "space", "Delete", "a"] { b.press(key); }
    b.write("Lunches");
    for _ in 0..14 { b.press("Enter"); }
    // Refused: the form is still there, filled
    b.sees(&["Say which mails the rule is for", "Lunches"]);
    for _ in 0..14 { b.press("Up"); }
    b.press("Down");
    b.sees(&["For the mails whose", "With *"]);
    b.keys(&["Down", "Down"]);
    b.write("[SPAM]*");
    b.sees(&["✓ Begins so"]);
    // The same in the other mode, then typed with slashes nobody needs
    b.keys(&["Up", "space"]);
    b.sees(&[r"^\[SPAM\]", "✓ Valid regular expression", r"Example: ^\["]);
    b.press("Down");
    b.press("Home");
    b.write("/");
    b.press("End");
    b.write(r"\/");
    b.sees(&["✓ Valid regular expression"]);
    b.keys(&["Down", "Left", "Down", "Down"]);
    b.app.paste("from:ann");
    b.sees(&["Whole search", "✓ Understood"]);
    for _ in 0..4 { b.press("Down"); }
    b.write("Food, Ann");
    b.press("Down");
    b.press("x");
    b.press("space");
    for _ in 0..6 { b.press("Enter"); }
    b.sees(&["Rule saved", "✓ Lunches", r"subject:/^\[SPAM\]/ or from:ann → tag Food"]);
    assert_eq!(file(&b), "# Mine\n\n- name: Lunches\n  when:\n  - subject:/^\\[SPAM\\]/\n  - from:ann\n  do:\n  - tag: Food\n  - tag: Ann\n  - read\n");
    // Opened again and left as it is
    b.press("Enter");
    b.sees(&["From  ", "ann", "Mark as read", "leave it in the inbox", "One of the lines is enough"]);
    b.press("Escape");
    b.press("space");
    assert!(file(&b).ends_with("  - read\n  enabled: false\n"));
    b.press("e");
    b.sees(&["rules.yaml", "- name: Lunches"]);
}

#[test]
fn rules_moved_and_deleted() {
    let mut b = rules("- name: One\n  when: a\n  do: read # this\n- name: Two\n  when: b\n  do: star\n");
    b.press("shift+Down");
    assert!(file(&b).starts_with("- name: Two") && file(&b).contains("read # this"));
    b.press("Delete");
    b.sees(&["Delete “One”?"]);
    b.press("n");
    b.press("shift+Up");
    b.press("shift+Up");
    assert!(file(&b).starts_with("- name: One"));
    for _ in 0..2 { b.press("Delete"); }
    assert_eq!(file(&b), "- name: Two\n  when: b\n  do: star\n");
}

#[test]
fn a_mistake_in_the_file_is_told() {
    let mut b = rules("- when: form:paul\n  do: read\n");
    b.press("a");
    b.sees(&["rules.yaml has a mistake", "form:paul"]);
    assert!(b.app.panel_lines(crate::tui::settings::Tab::Rules).is_empty());
}

#[test]
fn searched_while_typing() {
    let mut b = bench();
    b.sees(&["⌕ Search all the mails ("]);
    b.click("Search all the mails");
    b.write("noo");
    b.sees(&["Search: noo", "Lunch", "attachment:yes"]);
    assert_eq!(b.app.mails.len(), 1);
    for _ in 0..3 { b.press("Backspace"); }
    // Nothing typed, or a filter without its value: the list as it was
    b.app.paste("from:");
    assert!(b.app.mails.len() > 1 && b.app.searched().is_empty() && b.app.finding.is_some());
    b.write("nobody");
    assert!(b.app.mails.is_empty());
    b.press("Escape");
    assert!(b.app.mails.len() > 1 && b.app.finding.is_none());
    b.press("/");
    b.write("subject:/^lun");
    b.sees(&["✗ Regular expression not finished"]);
    b.write("/");
    b.sees(&["✓ Valid regular expression", "Lunch"]);
    assert_eq!(b.app.mails.len(), 1);
}

#[test]
fn searched_from_a_mail_read() {
    let mut b = bench();
    b.app.keep_settings(Settings { beside: false, ..b.app.settings.clone() });
    b.on("Lunch");
    b.press("Enter");
    b.press("/");
    b.write("noon");
    b.sees(&["Search: noon", "Lunch"]);
    b.press("Enter");
    b.press("Enter");
    assert!(b.app.reading.is_some());
}
