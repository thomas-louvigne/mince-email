//! The attachments saved, shown in their folder and looked at.

use super::*;
use mince_backend::testing::pictures;
use mince_backend::Error;
use mince_core::keybindings::MailAction;
use ratatui::style::Color;

/// The mail `Photos` read, the keyboard on its attachments.
fn photos() -> Bench {
    let mut b = bench();
    b.fake.world().put("INBOX", pictures());
    b.app.engine.sync_all();
    b.wait();
    b.on("Photos");
    b.press("Enter");
    b.app.focus = Focus::Attachments;
    // Drawn in the background once shown
    b.wait();
    b.wait();
    b
}

#[test]
fn saved_where_the_user_wants() {
    let mut b = photos();
    let there = b.dir.path().join("There");
    b.app.show_file = |_| Err(Error::NotFound);
    b.app.mail_action(MailAction::ShowInFolder);
    assert_eq!(b.app.status, (b.app.t("nothing_saved"), true));
    b.press("Enter");
    b.sees(&["Folder to save in", "Downloads"]);
    // Given up, nothing is saved
    b.press("Escape");
    assert!(!b.dir.path().join("Downloads").exists());
    b.press("Enter");
    b.press("ctrl+u");
    b.write(there.to_str().unwrap());
    b.press("Enter");
    assert_eq!(std::fs::read_dir(&there).unwrap().count(), 1);
    b.sees(&["Saved in", "✓ sea.png"]);
    // The folder is shown, and proposed for the next ones
    b.app.show_file = |p| if p.ends_with("There/sea.png") { Err(Error::Storage("shown".into())) } else { Ok(()) };
    b.app.mail_action(MailAction::ShowInFolder);
    assert!(b.app.status.0.contains("shown"));
    b.press("Down");
    b.app.mail_action(MailAction::ShowInFolder);
    assert_eq!(b.app.status.0, b.app.t("nothing_saved"));
    b.app.focus = Focus::Reader;
    b.app.mail_action(MailAction::SaveAttachments);
    b.press("Enter");
    assert_eq!(std::fs::read_dir(&there).unwrap().count(), 4);
}

#[test]
fn looked_at_in_the_place_of_the_mail() {
    let mut b = photos();
    // How many cells have a colour of this sort, as only images have
    let cells = |b: &mut Bench, like: fn(u8, u8, u8) -> bool| {
        b.screen();
        b.terminal.backend().buffer().content().iter().filter(|c| [c.fg, c.bg].iter().any(|c| matches!(c, Color::Rgb(r, g, b) if like(*r, *g, *b)))).count()
    };
    // The image, then the page
    assert!(cells(&mut b, |r, g, b| (r, g, b) == (0, 200, 0)) > 0, "{}", b.screen());
    b.press("Down");
    b.wait();
    assert!(cells(&mut b, |r, g, b| r > 250 && g > 250 && b > 250) > 100, "{}", b.screen());
    b.press("Down");
    b.wait();
    b.sees(&["No preview of this file"]);
    // A text has none: the mail stays
    b.press("Down");
    b.sees(&["Look"]);
    b.press("Up");
    b.press("Up");
    b.app.focus = Focus::Reader;
    b.sees(&["Look"]);
    // In a narrow terminal, under the list
    b.app.focus = Focus::Attachments;
    b.terminal = Terminal::new(TestBackend::new(60, 30)).unwrap();
    b.screen();
    b.wait();
    assert!(cells(&mut b, |r, g, b| r > 250 && g > 250 && b > 250) > 100);
    b.sees(&["bill.pdf"]);
}

#[test]
fn the_images_of_a_sender_remembered() {
    let mut b = bench();
    b.on("All");
    b.press("shift+I");
    b.sees(&["The remote images of ann@x.org will always be shown."]);
    assert_eq!(b.app.settings.image_senders, ["ann@x.org"]);
}

#[test]
fn a_sender_that_may_be_a_false_one() {
    let mut b = bench();
    b.fake.world().put("INBOX", b"Authentication-Results: mx.x.org; dmarc=fail\r\nFrom: a@bank.fr\r\nSubject: Urgent\r\nMessage-ID: <u@x>\r\n\r\nPay".to_vec());
    b.app.engine.sync_all();
    b.wait();
    b.on("Urgent");
    b.press("Enter");
    b.sees(&["could not verify its sender"]);
}
