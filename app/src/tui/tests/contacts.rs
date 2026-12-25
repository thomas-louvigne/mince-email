//! The tab of the contacts.

use super::*;

/// With two contacts, in the tab.
fn connected() -> Bench {
    let mut b = bench();
    for (name, more) in [("Ann Lee", "N:Lee;Ann;;;\r\nEMAIL;TYPE=HOME:ann@x.org\r\nEMAIL;TYPE=WORK:ann@work.org\r\nNOTE:one\\ntwo\r\n"), ("Bob", "TEL;TYPE=CELL:06 12\r\nEMAIL:bob@x.org\r\n")] {
        b.fake.world().cards.insert(format!("/books/me/main/{name}.vcf"), (1, format!("BEGIN:VCARD\r\nFN:{name}\r\n{more}END:VCARD\r\n")));
    }
    b.press("F9");
    // The login of the mails was tried: the server is then set under the accounts
    b.sees(&["does not open your contacts"]);
    b.press("c");
    // In the account, with its login
    b.sees(&["Server of the contacts", "https://imap.x.org", "me@x.org", "empty: that of the mails"]);
    for _ in 0..30 { b.press("Backspace"); }
    b.write("https://dav.org");
    b.press("Enter");
    for _ in 0..30 { b.press("Backspace"); }
    b.app.paste("me");
    b.press("Enter");
    b.write("wrong");
    assert!(!b.screen().contains("wrong"));
    b.press("Enter");
    b.sees(&["refused the login"]);
    for _ in 0..5 { b.press("Backspace"); }
    b.press("Enter");
    b.sees(&["2 found", "https://dav.org"]);
    b.press("F9");
    b.sees(&["Ann Lee", "Mail (home): ann@x.org"]);
    b
}

#[test]
fn looked_for_and_written_to() {
    let mut b = connected();
    b.press("/");
    b.write("06 1");
    b.press("Enter");
    b.sees(&["Contacts (1)", "Phone (mobile): 06 12"]);
    b.press("Enter");
    b.sees(&["To: Bob <bob@x.org>"]);
    assert_eq!((b.app.tabs.at(), b.app.focus), (0, Focus::Compose));
    b.press("F9");
    b.press("Escape");
    b.sees(&["Contacts (2)"]);
    // Two addresses: one is chosen
    b.press("Home");
    b.press("Enter");
    b.write("work");
    b.press("Enter");
    b.sees(&["To: Ann Lee <ann@work.org>"]);
    b.press("F9");
    b.press("Escape");
    assert!(!b.app.in_contacts() && b.app.popup.is_none());
}

#[test]
fn made_changed_and_deleted() {
    let mut b = connected();
    b.press("n");
    b.press("Up");
    for _ in 0..15 { b.press("Down"); }
    b.press("Enter");
    b.sees(&["at least a name"]);
    for _ in 0..15 { b.press("Up"); }
    b.write("Zoé");
    for _ in 0..15 { b.press("Down"); }
    b.press("Enter");
    b.sees(&["Contact saved.", "Contacts (3)"]);
    assert_eq!(b.app.cards.current().unwrap().name, "Zoé");
    // A note of several lines stays so
    b.press("Home");
    b.press("e");
    b.write("a");
    for _ in 0..16 { b.press("Enter"); }
    assert_eq!((b.app.cards.current().unwrap().name.as_str(), b.app.cards.current().unwrap().note.as_str()), ("Anna Lee", "one\ntwo"));
    b.press("Delete");
    b.sees(&["Delete Anna Lee?"]);
    b.press("y");
    b.sees(&["Contact deleted.", "Contacts (2)"]);
    assert_eq!(b.fake.world().cards.len(), 2);
    b.press("F5");
    b.sees(&["Contacts up to date."]);
    b.run("New contact");
    b.sees(&["First name"]);
    b.press("Escape");
    b.press("End");
    b.press("Down");
    assert_eq!(b.app.cards.at, 1);
}

#[test]
fn under_their_labels() {
    let mut b = connected();
    for (name, labels) in [("Ann Lee", "Work,Club"), ("Cid", "Work")] { b.fake.world().cards.insert(format!("/books/me/main/{name}.vcf"), (7, format!("BEGIN:VCARD\r\nFN:{name}\r\nCATEGORIES:{labels}\r\nEND:VCARD\r\n"))); }
    b.press("F5");
    b.wait();
    b.press("l");
    assert!(b.app.settings.contacts_by_label);
    b.sees(&["Contacts (3)", "▸ Club (1)", "▸ Work (2)", "▸ No label (1)", "Choose a contact."]);
    b.press("Down");
    b.press("Enter");
    b.sees(&["▾ Work (2)", "  Ann Lee", "  Cid"]);
    b.press("Down");
    b.sees(&["Labels: Work, Club"]);
    // Looked for: everything is open, on the first contact, then the same one stays
    b.press("/");
    b.write("bob");
    b.press("Enter");
    b.sees(&["▾ No label (1)", "Phone (mobile): 06 12"]);
    b.press("Escape");
    assert_eq!((b.app.cards.rows().len(), b.app.cards.at), (5, 4));
    b.press("Up");
    b.press("l");
    b.sees(&["Contacts (3)"]);
    assert!(!b.app.cards.by_label && b.app.cards.current().unwrap().name == "Cid" && !b.screen().contains("Club (1)"));
}

#[test]
fn imported_from_a_file() {
    let mut b = connected();
    let path = b.app.engine.paths.config.join("in.csv");
    std::fs::write(&path, "First Name,E-mail 1 - Value\nCid,c@x.org\n,\n").unwrap();
    for (replace, seen) in [("Add", "1 contacts imported."), ("Replace", "in the place of 3")] {
        b.press("i");
        b.app.paste(&path.display().to_string());
        b.press("Enter");
        b.wait();
        b.sees(&["1 contacts in the file", "Mine & co"]);
        b.write(replace);
        b.press("Enter");
        if replace == "Replace" { b.sees(&["Delete the 3 contacts of Mine & co"]); b.press("y"); }
        b.wait();
        b.sees(&[seen]);
    }
    b.sees(&["Contacts (1)", "Cid"]);
    std::fs::write(&path, "a,b\n1,2").unwrap();
    b.press("i");
    b.app.paste(&path.display().to_string());
    b.press("Enter");
    b.wait();
    b.sees(&["No contact was found in this file"]);
}

#[test]
fn disconnected() {
    let mut b = connected();
    b.press("c");
    b.sees(&["empty: unchanged"]);
    for _ in 0.."https://dav.org".len() { b.press("Backspace"); }
    for _ in 0..3 { b.press("Enter"); }
    b.sees(&["Contacts disconnected", "Not connected"]);
    b.press("F9");
    b.sees(&["Contacts (0)", "Connect your address book"]);
    assert_eq!(b.fake.world().cards.len(), 2);
    // From there, a search of the mails is in the mailbox
    b.press("ctrl+shift+f");
    b.write("noon");
    b.press("Enter");
    assert!(b.app.tabs.at() == 0 && b.app.mails.len() == 1);
}

#[test]
fn proposed_as_a_recipient_is_typed() {
    let mut b = connected();
    b.press("Escape");
    b.press("ctrl+n");
    b.write("ann");
    b.sees(&["Ann Lee <ann@x.org>", "Ann Lee <ann@work.org>"]);
    b.press("Down");
    b.press("Enter");
    b.sees(&["To: Ann Lee <ann@work.org>,"]);
    // Tab takes one too, and goes to the subject
    b.write("bo");
    b.press("Tab");
    let to = |b: &Bench| b.app.compose.as_ref().unwrap().now().to;
    assert_eq!((to(&b).as_str(), b.app.compose.as_ref().unwrap().field), ("Ann Lee <ann@work.org>, Bob <bob@x.org>, ", Some(3)));
    b.press("shift+Tab");
    b.write("lee");
    b.sees(&["ann@x.org"]);
    b.press("Escape");
    assert!(!b.screen().contains("ann@x.org") && b.app.compose.as_ref().unwrap().field == Some(0));
    b.press("Tab");
    assert!(to(&b).ends_with(", lee") && b.app.compose.as_ref().unwrap().field == Some(3));
    // Nothing is proposed for the subject
    b.write("lee");
    assert!(!b.screen().contains("ann@x.org"));
}

#[test]
fn labels_changed_and_proposed() {
    let mut b = connected();
    b.fake.world().cards.insert("/books/me/main/Cid.vcf".into(), (7, "BEGIN:VCARD\r\nFN:Cid\r\nCATEGORIES:Work,Club\r\nEND:VCARD\r\n".into()));
    b.press("F5");
    b.wait();
    b.press("Home");
    b.press("e");
    for _ in 0..9 { b.press("Down"); }
    b.write("wo");
    b.sees(&["Labels (with commas between)", " Work "]);
    // Escape hides them, the form stays
    b.press("Escape");
    assert!(b.app.cards.form.as_ref().is_some_and(|f| f.names.list.is_empty()));
    b.write("r");
    b.press("Down");
    b.press("Enter");
    b.sees(&["Work, "]);
    // A new one, then the next field and the end
    b.write("Clu");
    b.press("Enter");
    // An address, then the note, the last one
    b.write("1 rue Haute");
    b.press("Down");
    b.press("Down");
    b.write("Lyon");
    for _ in 0..4 { b.press("Enter"); }
    b.wait();
    b.sees(&["Contact saved.", "Labels: Work, Clu", "Address: 1 rue Haute, Lyon"]);
    assert_eq!(b.app.cards.current().unwrap().labels, ["Work", "Clu"]);
}
