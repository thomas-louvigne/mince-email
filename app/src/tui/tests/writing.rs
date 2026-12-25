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

#[test]
fn an_image_seen_under_its_line() {
    let mut b = bench();
    let path = b.dir.path().join("sea.png");
    std::fs::write(&path, mince_backend::testing::picture(60, 40)).unwrap();
    b.press("ctrl+n");
    b.app.insert_image(path.to_str().unwrap());
    let green = |b: &mut Bench| { b.screen(); b.terminal.backend().buffer().content().iter().filter(|c| [c.fg, c.bg].contains(&ratatui::style::Color::Rgb(0, 200, 0))).count() };
    assert_eq!(green(&mut b), 0);
    b.wait();
    assert!(green(&mut b) > 10, "{}", b.screen());
    // The line after it is under it, and a click there finds it
    b.press("Enter");
    b.write("under");
    let (link, under) = (b.place("sea.png"), b.place("under"));
    assert!(under.1 > link.1 + 5, "{link:?} {under:?}");
    b.press("ctrl+Home");
    b.click("under");
    assert_eq!(b.app.compose.as_ref().unwrap().editor.line(), 1);
    // One that can't be read says so
    let wrong = b.dir.path().join("wrong.png");
    std::fs::write(&wrong, "x").unwrap();
    b.app.insert_image(wrong.to_str().unwrap());
    b.screen();
    b.wait();
    b.sees(&["No preview of this file"]);
}
