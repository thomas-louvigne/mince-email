//! The bar over the mail written, the copies, and the mail put away.

use super::*;

#[test]
fn the_bar_writes() {
    let mut b = bench();
    b.press("ctrl+n");
    b.press("ctrl+shift+m");
    b.click("[B]");
    b.write("bold");
    assert_eq!(b.app.compose.as_ref().unwrap().editor.text(), "**bold**");
    b.click("[•]");
    assert_eq!(b.app.compose.as_ref().unwrap().editor.text(), "- **bold**");
    let image = b.dir.path().join("a b.png");
    std::fs::write(&image, "x").unwrap();
    for _ in 0..2 {
        b.click("[▣]");
        b.app.paste(&image.display().to_string());
        b.press("Enter");
    }
    let c = b.app.compose.as_ref().unwrap();
    assert_eq!((c.editor.text().matches("![](").count(), c.draft.attachments.len()), (2, 1));
    b.click("[▣]");
    b.write("notes.txt");
    b.press("Enter");
    b.sees(&["This file is not an image"]);
}

#[test]
fn copies_on_demand() {
    let mut b = bench();
    b.press("ctrl+n");
    assert!(!b.screen().contains("Bcc: "));
    b.write("ann@x.org");
    b.press("Enter");
    b.write("Hello");
    b.sees(&["Subject: Hello"]);
    b.click("[+ Cc Bcc]");
    b.write("bob@x.org");
    b.sees(&["Cc: bob@x.org", "Bcc: "]);
    assert!(!b.screen().contains("[+ Cc"));
    b.press("ctrl+w");
    // A draft that has some shows them
    let draft = b.app.engine.drafts().remove(0);
    b.app.compose(draft.draft, Some(draft.file));
    b.sees(&["Cc: bob@x.org"]);
}

#[test]
fn a_mail_opened_puts_away_the_one_written() {
    let mut b = bench();
    b.press("ctrl+n");
    b.write("ann@x.org");
    b.click("Lunch");
    assert!(b.app.compose.is_none() && b.app.reading.is_some() && b.app.focus == Focus::Reader);
    assert_eq!(b.app.engine.drafts()[0].draft.to, "ann@x.org");
    b.sees(&["Draft saved"]);
}
