//! New versions found, skipped, or not looked for.

use super::*;
use mince_core::update::MANIFEST;

#[test]
fn a_new_version_is_offered() {
    let b = bench();
    let publish = |text: &str| { b.fake.world().pages.insert(MANIFEST.into(), text.into()); };
    // Nothing published, or no network: only told when asked
    assert_eq!(b.engine.new_version(false), Ok(None));
    assert!(matches!(b.engine.new_version(true), Err(Error::Network(_))));
    publish("<html>");
    assert_eq!(b.engine.new_version(false), Ok(None));
    assert!(matches!(b.engine.new_version(true), Err(Error::Network(_))));
    publish(&format!("{{\"version\":\"{}\"}}", env!("CARGO_PKG_VERSION")));
    assert_eq!(b.engine.new_version(true), Ok(None));
    publish(r#"{"version":"99.0.0","platforms":{},"changelog":[{"version":"99.0.0","date":null,"en":["Better"]}]}"#);
    let update = b.engine.new_version(false).unwrap().unwrap();
    assert_eq!((update.version.as_str(), update.changes[0].items("fr")), ("99.0.0", &["Better".to_string()][..]));
    let set = |s: Settings| b.engine.set_settings(s).unwrap();
    for s in [Settings { skipped_version: "99.0.0".into(), ..Settings::default() }, Settings { check_updates: false, ..Settings::default() }] {
        set(s);
        assert_eq!(b.engine.new_version(false), Ok(None));
        assert!(b.engine.new_version(true).unwrap().is_some());
    }
    set(Settings { skipped_version: "98.0.0".into(), ..Settings::default() });
    assert!(b.engine.new_version(false).unwrap().is_some());
}
