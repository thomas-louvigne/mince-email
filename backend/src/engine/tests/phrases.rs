//! The phrases of the empty folders, in their files.

use super::*;

#[test]
fn kept_in_files_and_changed() {
    let b = bench();
    b.engine.set_settings(Settings { language: "en".into(), ..b.engine.settings() }).unwrap();
    let dir = b.engine.synced().0.join("phrases");
    let first = b.engine.phrases();
    assert_eq!((first.inbox.len(), first.spam.len(), dir.exists()), (10, 10, false));
    // The file starts with those of the program
    let (name, was) = b.engine.read_file(ConfigFile::SpamPhrases, "").unwrap();
    assert_eq!((name.as_str(), was.lines().count()), ("spam.txt", 10));
    b.engine.save_file(ConfigFile::SpamPhrases, &was, "Mine: [1\n\nTwo").unwrap();
    assert_eq!((b.engine.phrases().spam, b.engine.phrases().inbox), (vec!["Mine: [1".to_string(), "Two".into()], first.inbox));
    // Opened again as the user left it, even empty
    b.engine.save_file(ConfigFile::SpamPhrases, "Mine: [1\n\nTwo", "").unwrap();
    assert_eq!((b.engine.read_file(ConfigFile::SpamPhrases, "").unwrap().1, b.engine.phrases().spam), (String::new(), vec![]));
}
