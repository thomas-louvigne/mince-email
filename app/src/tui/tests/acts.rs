//! Several mails at once, tags, undoing.

use super::*;

#[test]
fn several_selected_then_archived_then_back() {
    let mut b = bench();
    b.app.focus = Focus::Mails;
    b.press("Home");
    b.keys(&["x", "x"]);
    b.sees(&["2 selected", "✓"]);
    b.press("e");
    b.app.luck = 3;
    b.sees(&["All sorted", "2 mails archived.", "Ctrl+Z to undo"]);
    b.press("ctrl+z");
    assert_eq!(b.app.mails.len(), 2);
    b.sees(&["Undone."]);
    b.press("ctrl+a");
    assert_eq!(b.app.picked.len(), 2);
    b.press("Escape");
    assert!(b.app.picked.is_empty());
    b.press("ctrl+z");
    b.sees(&["Nothing to undo."]);
}

#[test]
fn sorted_one_after_the_other() {
    let mut b = bench();
    b.app.focus = Focus::Mails;
    b.press("Home");
    b.press("Enter");
    let first = b.app.reading.as_ref().unwrap().mail.envelope.subject.clone();
    // The next one takes the place of the one deleted
    b.press("Delete");
    assert_ne!(b.app.reading.as_ref().unwrap().mail.envelope.subject, first);
    b.press("Delete");
    assert!(b.app.reading.is_none() && b.app.focus == Focus::Mails && b.app.mails.is_empty());
    // Refused by the server, what was shown comes back
    b.press("ctrl+z");
    b.fake.world().down = true;
    b.press("a");
    assert!(b.app.status.1 && b.app.mails.len() == 1 && b.app.pending.is_empty());
}

#[test]
fn a_folded_conversation_goes_as_one() {
    let mut b = bench();
    let answer = String::from_utf8(message("<b@x>", "Re: Lunch", "Yes")).unwrap().replacen("Subject", "References: <a@x>\r\nSubject", 1);
    b.fake.world().put("INBOX", answer.into_bytes());
    b.app.engine.sync_all();
    b.wait();
    b.app.row_at = b.app.rows.iter().position(|r| r.count == 2).unwrap();
    b.app.focus = Focus::Mails;
    b.press("a");
    assert_eq!(b.app.mails.len(), 1);
    b.sees(&["2 mails archived."]);
}

#[test]
fn the_triangle_unfolds_a_conversation() {
    let mut b = bench();
    let answer = String::from_utf8(message("<b@x>", "Re: Lunch", "Yes")).unwrap().replacen("Subject", "References: <a@x>\r\nSubject", 1);
    b.fake.world().put("INBOX", answer.into_bytes());
    b.app.engine.sync_all();
    b.wait();
    assert_eq!(b.screen().matches('▸').count(), 1);
    b.click("▸");
    assert!(b.app.reading.is_none() && b.app.rows.iter().any(|r| r.count == 0));
    b.click("▾");
    b.sees(&["▸"]);
    assert!(b.app.rows.iter().all(|r| r.count > 0));
}

#[test]
fn tags_put_and_taken_away() {
    let mut b = bench();
    b.on("Lunch");
    b.press("l");
    b.write("Family");
    b.sees(&["Create “Family”"]);
    b.press("Enter");
    b.sees(&["[Family]", "Mail tagged."]);
    // Beside the date, on the line of the name
    let date = crate::dates::short(b.app.mails[0].date);
    b.sees(&[&format!("[Family] {date}")]);
    assert_eq!(b.fake.world().folders["Family"].len(), 1);
    b.on("Lunch");
    b.press("Enter");
    b.sees(&["Tags: Family"]);
    b.press("l");
    b.sees(&["✓ Family"]);
    b.press("Enter");
    assert!(b.fake.world().folders["Family"].is_empty() && !b.screen().contains("[Family]"));
}

#[test]
fn a_mail_sent_taken_back() {
    let mut b = bench();
    b.app.engine.set_settings(Settings { undo_send_seconds: 30, ..b.app.settings.clone() }).unwrap();
    b.app.load_settings();
    b.press("ctrl+n");
    b.write("ann@x.org");
    b.app.send();
    b.sees(&["leaves in 30 s", "Ctrl+Z to undo"]);
    b.app.leaves.as_mut().unwrap().0 -= Duration::from_secs(12);
    assert!(b.app.listen());
    b.sees(&["leaves in 18 s", "Ctrl+Z to undo"]);
    // It waits in the background from now on
    let end = Instant::now() + Duration::from_secs(5);
    while b.app.compose.is_none() { assert!(Instant::now() < end); b.app.undo(); std::thread::sleep(Duration::from_millis(5)); b.app.listen(); }
    b.wait();
    assert!(b.fake.world().sent.is_empty() && b.app.engine.drafts().len() == 1);
    b.sees(&["To: ann@x.org"]);
}

#[test]
fn searched_with_filters() {
    let mut b = bench();
    b.press("ctrl+shift+f");
    b.sees(&["from:paul"]);
    b.write("from:ann attachment:yes");
    b.press("Enter");
    assert_eq!(b.app.mails.iter().map(|e| e.subject.as_str()).collect::<Vec<_>>(), ["All"]);
}

#[test]
fn dragged_to_a_folder() {
    let mut b = bench();
    b.fake.world().folders.insert("Spam".into(), Default::default());
    b.app.engine.sync_all();
    b.wait();
    let (down, drag, up) = (MouseEventKind::Down(MouseButton::Left), MouseEventKind::Drag(MouseButton::Left), MouseEventKind::Up(MouseButton::Left));
    b.mouse(down, "Lunch");
    assert!(b.app.reading.is_none());
    b.mouse(drag, "Starred");
    b.sees(&["Lunch → …"]);
    b.mouse(drag, "  Spam");
    b.sees(&["Lunch → Spam"]);
    b.mouse(up, "  Spam");
    b.sees(&["Mail moved."]);
    assert!(b.app.reading.is_none() && b.app.mails.len() == 1);
    // There, it can be said not to be one
    b.press("!");
    b.sees(&["This mail is not in the spam."]);
    b.click("  Spam");
    b.click("Lunch");
    b.sees(&["This mail is in the spam. !: Not spam"]);
    b.press("!");
    b.sees(&["is told it is not spam"]);
    assert_eq!(b.fake.world().judged.last(), Some(&("Spam".to_string(), false)));
    // All those selected go together; a key lets them go
    b.press("Home");
    b.click("Inbox");
    b.press("ctrl+a");
    b.mouse(down, "Lunch");
    b.mouse(drag, "Trash");
    b.sees(&["2 mails → Trash"]);
    b.press("Escape");
    b.mouse(up, "Trash");
    assert_eq!(b.app.mails.len(), 2);
    b.mouse(down, "Lunch");
    b.mouse(drag, "Trash");
    b.mouse(up, "Trash");
    b.sees(&["2 mails deleted."]);
}

#[test]
fn folders_in_others() {
    let mut b = bench();
    b.app.focus = Focus::Mails;
    b.press("shift+m");
    b.sees(&["Name of the new folder"]);
    b.write("Clients");
    b.press("Enter");
    b.sees(&["Folder “Clients” created.", "  Clients"]);
    // A new tag asks which one it goes in
    b.on("Lunch");
    b.press("l");
    b.write("Dupont");
    b.press("Enter");
    b.sees(&["Where does “Dupont” go?", "On its own", "In Clients"]);
    let mut colour = |text: &str| { let at = b.place(text); b.terminal.backend().buffer()[at].fg };
    assert_eq!((colour("On its own"), colour("In Clients")), (ratatui::style::Color::Yellow, ratatui::style::Color::Reset));
    b.write("cli");
    b.press("Enter");
    b.sees(&["Mail tagged.", "    Dupont"]);
    assert_eq!(b.fake.world().folders["Clients.Dupont"].len(), 1);
}

/// The right button on `text`.
fn right(b: &mut Bench, text: &str) { b.mouse(MouseEventKind::Down(MouseButton::Right), text); }

#[test]
fn the_menu_of_a_folder() {
    let mut b = bench();
    right(&mut b, "◉ work");
    b.sees(&["New tag…"]);
    assert!(!b.screen().contains("Rename"));
    b.press("Enter");
    b.write("Clients");
    b.press("Enter");
    right(&mut b, "  Clients");
    b.write("new tag in");
    b.press("Enter");
    b.write("Dupont");
    b.press("Enter");
    b.sees(&["Folder “Clients/Dupont” created.", "    Dupont"]);
    b.click("    Dupont");
    b.press("shift+F10");
    b.write("rename");
    b.press("Enter");
    // In its line, not over the screen
    b.sees(&["    Dupont"]);
    assert!(b.app.popup.is_none() && !b.screen().contains("New name"));
    b.write("x");
    b.sees(&["    Dupontx"]);
    b.press("Escape");
    assert!(b.app.renaming.is_none() && !b.screen().contains("Dupontx"));
    b.press("shift+F10");
    b.write("rename");
    b.press("Enter");
    b.app.paste("e");
    b.press("Enter");
    b.sees(&["Tag renamed “Duponte”.", "    Duponte"]);
    assert_eq!(b.app.source, Source::Folder { account: "work".into(), name: "Clients.Duponte".into() });
    right(&mut b, "    Duponte");
    b.write("delete");
    b.press("Enter");
    b.sees(&["Its mails are kept"]);
    b.press("y");
    b.sees(&["Tag “Duponte” deleted."]);
    assert_eq!(b.fake.world().folders.keys().filter(|f| f.contains("Clients")).count(), 1);
}

#[test]
fn the_menu_of_a_mail() {
    let mut b = bench();
    b.fake.world().folders.insert("Spam".into(), Default::default());
    b.app.engine.sync_all();
    b.wait();
    b.app.refresh();
    right(&mut b, "Lunch");
    b.sees(&["Reply", "remove a tag", "Mark as spam", "Delete"]);
    b.write("spam");
    b.press("Enter");
    b.sees(&["Moved to the spam."]);
    assert_eq!(b.fake.world().folders["Spam"].len(), 1);
    right(&mut b, "Hello");
    b.press("Enter");
    b.sees(&["To: Ann"]);
}

#[test]
fn a_tag_dragged_then_coloured() {
    let mut b = bench();
    for name in ["Bills", "Clients"] { b.app.engine.create_folder("work", name).unwrap(); }
    b.app.refresh();
    let (down, drag, up) = (MouseEventKind::Down(MouseButton::Left), MouseEventKind::Drag(MouseButton::Left), MouseEventKind::Up(MouseButton::Left));
    b.click("  Bills");
    b.mouse(down, "  Bills");
    b.mouse(drag, "Inbox");
    b.sees(&["Bills → …"]);
    b.mouse(drag, "  Clients");
    b.sees(&["Bills → Clients"]);
    b.mouse(up, "  Clients");
    b.sees(&["Tag “Bills” moved.", "    Bills"]);
    assert_eq!(b.app.source, Source::Folder { account: "work".into(), name: "Clients.Bills".into() });
    right(&mut b, "    Bills");
    b.write("colour");
    b.press("Enter");
    b.write("orange");
    b.press("Enter");
    b.sees(&[" [Bills]"]);
    let at = b.place(" [Bills]");
    assert_eq!(b.terminal.backend().buffer()[(at.0 + 1, at.1)].fg, ratatui::style::Color::Indexed(208));
    // On the account, out of the other; its colour follows
    b.mouse(down, " [Bills]");
    b.mouse(drag, "◉ work");
    b.mouse(up, "◉ work");
    b.sees(&["Tag “Bills” moved.", " [Bills]"]);
    assert_eq!(b.app.settings.tag_colors.keys().collect::<Vec<_>>(), ["Bills"]);
    right(&mut b, " [Bills]");
    b.write("colour");
    b.press("Enter");
    b.press("Enter");
    assert!(b.app.settings.tag_colors.is_empty() && !b.screen().contains(" [Bills]"));
}

#[test]
fn a_colour_goes_to_the_tags_inside() {
    let mut b = bench();
    for name in ["Clients", "Clients.Dupont"] { b.fake.world().folders.insert(name.into(), Default::default()); }
    b.app.engine.sync_all();
    b.app.refresh();
    right(&mut b, "  Clients");
    b.write("colour");
    b.press("Enter");
    b.write("orange");
    b.press("Enter");
    b.sees(&[" [Clients]", " [Dupont]"]);
}

#[test]
fn every_spam_deleted_then_back() {
    let mut b = bench();
    for id in ["<s1@x>", "<s2@x>"] { b.fake.world().put("Spam", mince_backend::testing::message(id, "Win", "x")); }
    b.app.engine.sync_all();
    b.wait();
    b.app.refresh();
    b.press("shift+Delete");
    b.sees(&["Open the spam folder first."]);
    // From the menu of the folder, whatever the list shows
    right(&mut b, "  Spam");
    b.sees(&["Delete all the spam"]);
    b.write("all the spam");
    b.press("Enter");
    b.sees(&["2 mails", "undo"]);
    let count = |b: &Bench, name: &str| b.fake.world().folders.get(name).map_or(0, |f| f.len());
    assert_eq!((count(&b, "Spam"), count(&b, "Trash")), (0, 2));
    b.press("ctrl+z");
    assert_eq!((count(&b, "Spam"), count(&b, "Trash")), (2, 0));
    // From the list, with its button told
    b.click("  Spam");
    b.sees(&["Delete all the spam"]);
    b.press("shift+Delete");
    assert_eq!((count(&b, "Spam"), count(&b, "Trash")), (0, 2));
    b.press("shift+Delete");
    b.sees(&["There is no spam here."]);
}

#[test]
fn the_trash_emptied_once_asked() {
    let mut b = bench();
    b.on("Lunch");
    b.run("Delete");
    b.wait();
    b.app.engine.sync_all();
    b.wait();
    b.app.empty_trash(&Source::Inboxes);
    b.sees(&["Open the trash first."]);
    b.click("Trash");
    b.sees(&["Lunch", "Empty the trash"]);
    let left = |b: &Bench| b.fake.world().folders["Trash"].len();
    let before = left(&b);
    b.press("ctrl+shift+Delete");
    b.sees(&["for good?"]);
    b.press("n");
    b.wait();
    assert_eq!((left(&b), b.app.mails.len()), (before, before));
    // From the menu of the folder, whatever the list shows
    b.click("Inbox");
    let at = b.app.entries.iter().position(|e| matches!(e, crate::tui::state::Entry::Folder(f) if f.name == "Trash")).unwrap();
    b.app.folder_menu(at);
    b.write("Empty");
    b.press("Enter");
    b.sees(&["for good?"]);
    b.press("y");
    b.wait();
    assert_eq!(left(&b), 0);
    b.click("Trash");
    b.app.empty_trash(&b.app.source.clone());
    b.sees(&["The trash is already empty."]);
}

#[test]
fn marked_read_or_not_from_the_menus() {
    let mut b = bench();
    let unread = |b: &Bench| b.app.mails.iter().filter(|e| !e.flags.seen).count();
    b.app.focus = Focus::Mails;
    b.press("ctrl+a");
    let all = b.app.mails.len();
    for (label, left) in [("Mark as unread", all), ("Mark as read", 0), ("Mark as unread", all)] {
        if unread(&b) == left { continue; }
        b.app.mail_menu(0);
        b.write(label);
        b.press("Enter");
        b.wait();
        assert_eq!((unread(&b), b.app.picked.len()), (left, all), "{label}");
    }
    let at = b.app.entries.iter().position(|e| matches!(e, crate::tui::state::Entry::Folder(f) if f.name == "INBOX")).unwrap();
    b.app.folder_menu(at);
    b.write("Mark all as read");
    b.press("Enter");
    b.wait();
    b.sees(&["2 mails marked as read.", "to undo"]);
    assert_eq!(unread(&b), 0);
    b.press("ctrl+z");
    b.wait();
    assert_eq!(unread(&b), all);
}

#[test]
fn the_rules_written_then_applied_from_the_menu() {
    let mut b = bench();
    b.app.edit_file(mince_core::wire::ConfigFile::Rules);
    b.sees(&["rules.yaml", "# The rules"]);
    let e = &mut b.app.compose.as_mut().unwrap().editor;
    let all = e.text().chars().count();
    e.put(0, all, "- when: de:ann\n  do: [star, archive]\n");
    b.press("ctrl+s");
    b.app.close_tab();
    let at = b.app.entries.iter().position(|e| matches!(e, crate::tui::state::Entry::Folder(f) if f.name == "INBOX")).unwrap();
    b.app.folder_menu(at);
    b.write("Apply the rules");
    b.press("Enter");
    b.wait();
    b.sees(&["The rules were applied to", "to undo"]);
    assert!(b.app.mails.is_empty());
    b.press("ctrl+z");
    b.wait();
    assert!(!b.app.mails.is_empty() && b.app.mails.iter().all(|e| !e.flags.starred));
}
