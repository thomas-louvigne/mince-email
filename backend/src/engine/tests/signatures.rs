//! The signatures, the one by default and those of the accounts.

use super::*;

fn body(b: &Bench) -> String { b.engine.new_draft("work").unwrap().body }

#[test]
fn made_changed_and_deleted() {
    let b = bench();
    assert_eq!((body(&b).as_str(), b.engine.signatures().len()), ("", 0));
    // The first one is the one by default
    assert_eq!(b.engine.save_signature(None, " Me ", "Ann\n\n").unwrap(), "Me.txt");
    b.engine.save_signature(None, "Work", "ACME").unwrap();
    assert_eq!(b.engine.signatures().iter().map(|s| (s.label(), s.text.as_str())).collect::<Vec<_>>(), [("Me", "Ann\n"), ("Work", "ACME\n")]);
    assert_eq!(body(&b), "\n\n-- \nAnn\n");
    // That of the account goes before it
    let account = b.engine.accounts().remove(0);
    b.engine.save_account(Some("work"), Account { signature: "Work.txt".into(), ..account }, "").unwrap();
    assert_eq!(body(&b), "\n\n-- \nACME\n");
    // Those who have it follow its new name
    b.engine.save_signature(Some("Work.txt"), "Office", "ACME 2").unwrap();
    b.engine.save_signature(Some("Me.txt"), "Ann", "Ann").unwrap();
    assert_eq!((b.engine.accounts()[0].signature.as_str(), b.engine.settings().signature.as_str(), b.engine.signatures().len()), ("Office.txt", "Ann.txt", 2));
    assert_eq!(body(&b), "\n\n-- \nACME 2\n");
    b.engine.delete_signature("Office.txt").unwrap();
    assert_eq!((body(&b).as_str(), b.engine.accounts()[0].signature.as_str()), ("\n\n-- \nAnn\n", ""));
    b.engine.delete_signature("Ann.txt").unwrap();
    assert_eq!((body(&b).as_str(), b.engine.settings().signature.as_str()), ("", ""));
}

#[test]
fn refused() {
    let b = bench();
    b.engine.save_signature(None, "Me", "Ann").unwrap();
    b.engine.save_signature(None, "Work", "ACME").unwrap();
    for name in ["", "../x", "a/b", "a\\b", ".hidden", "a\nb"] { assert_eq!(b.engine.save_signature(None, name, "x"), Err(Error::Config("error_signature_name")), "{name}"); }
    for was in [None, Some("Work.txt")] { assert_eq!(b.engine.save_signature(was, "Me", "x"), Err(Error::Config("error_signature_exists"))); }
    assert_eq!(b.engine.save_signature(None, "Other", " \n"), Err(Error::Config("error_signature_empty")));
    assert!(b.engine.delete_signature("../settings.yaml").is_err());
    assert_eq!(b.engine.signatures().iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Ann\n", "ACME\n"]);
}
