//! Tags, actions on several mails, and all of it undone.

use super::*;
use crate::testing::World;

fn named(name: &str) -> Action { Action::Tag(name.into(), true) }

fn taken(name: &str) -> Action { Action::Tag(name.into(), false) }

/// How many mails each folder of the server holds, the empty ones left out.
fn held(b: &Bench) -> Vec<(String, usize)> { let w: &World = &b.fake.world(); w.folders.iter().filter(|(_, m)| !m.is_empty()).map(|(n, m)| (n.clone(), m.len())).collect() }

fn holds(b: &Bench, wanted: &[(&str, usize)]) { assert_eq!(held(b), wanted.iter().map(|(n, c)| (n.to_string(), *c)).collect::<Vec<_>>()); }

fn one(b: &Bench, name: &str) -> Envelope { b.engine.mails(&folder("work", name)).unwrap().remove(0) }

fn undo(b: &Bench) -> Vec<MailId> {
    let done = b.engine.undo().unwrap().unwrap();
    assert_eq!(done.key, "undone");
    done.mails
}

#[test]
fn a_tag_is_a_folder_the_mail_is_also_in() {
    let b = bench();
    assert_eq!(b.engine.act(&[lunch(&b)], &named("Été")), Ok(true));
    holds(&b, &[("&AMk-t&AOk-", 1), ("INBOX", 2)]);
    assert_eq!(b.engine.open(&lunch(&b), false).unwrap().envelope.tags, ["Été"]);
    // Already there: nothing to do, nothing to undo
    assert_eq!(b.engine.act(&[lunch(&b)], &named(" Été")), Ok(false));
    // Read in one place, read in the other
    b.engine.act(&[lunch(&b)], &Action::Seen(true)).unwrap();
    assert!(one(&b, "&AMk-t&AOk-").flags.seen);
    assert_eq!(b.engine.mails(&Source::Search("noon".into())).unwrap().len(), 1);
    assert_eq!(b.engine.mails(&Source::Search("tag:ete".into())).unwrap().len(), 1);
    b.engine.act(&[lunch(&b)], &taken("Été")).unwrap();
    holds(&b, &[("INBOX", 2)]);
    undo(&b);
    holds(&b, &[("&AMk-t&AOk-", 1), ("INBOX", 2)]);
    for wrong in ["", "a*", "Trash"] { assert_eq!(b.engine.act(&[lunch(&b)], &named(wrong)), Err(Error::Config("error_tag_name")), "{wrong}"); }
}

#[test]
fn taking_a_tag_away_never_loses_a_mail() {
    let b = bench();
    b.engine.act(&[lunch(&b)], &named("Work")).unwrap();
    // Another program erased the other copy, and this one does not know yet
    let uid = lunch(&b).uid;
    b.fake.world().folders.get_mut("INBOX").unwrap().remove(&uid);
    b.engine.act(&[one(&b, "Work").id], &taken("Work")).unwrap();
    holds(&b, &[("Archive", 1), ("INBOX", 1)]);
    undo(&b);
    holds(&b, &[("INBOX", 1), ("Work", 1)]);
}

#[test]
fn deleted_everywhere_then_back_everywhere() {
    let b = bench();
    b.engine.act(&[lunch(&b)], &named("Work")).unwrap();
    b.engine.act(&[one(&b, "Work").id], &Action::Delete).unwrap();
    holds(&b, &[("INBOX", 1), ("Trash", 1)]);
    undo(&b);
    holds(&b, &[("INBOX", 2), ("Work", 1)]);
    // Archived from its tag, it leaves the inbox and keeps the tag
    b.engine.act(&[one(&b, "Work").id], &Action::Archive).unwrap();
    holds(&b, &[("Archive", 1), ("INBOX", 1), ("Work", 1)]);
    undo(&b);
    undo(&b);
    holds(&b, &[("INBOX", 2)]);
    assert_eq!(b.engine.undo(), Ok(None));
}

#[test]
fn many_at_once_and_one_after_the_other() {
    let b = bench();
    let both = || inbox(&b).into_iter().map(|e| e.id).collect::<Vec<_>>();
    b.engine.act(&both(), &Action::Star(true)).unwrap();
    b.engine.act(&both(), &Action::Archive).unwrap();
    holds(&b, &[("Archive", 2)]);
    let archived: Vec<MailId> = b.engine.mails(&folder("work", "Archive")).unwrap().into_iter().map(|e| e.id).collect();
    b.engine.act(&archived, &Action::Move("Sent".into())).unwrap();
    // Each step finds its mails again, whatever number the server gave them
    for place in ["Archive", "INBOX"] { undo(&b); holds(&b, &[(place, 2)]); }
    assert!(inbox(&b).iter().all(|e| e.flags.starred));
    undo(&b);
    assert!(inbox(&b).iter().all(|e| !e.flags.starred));
    // Opening a mail is not an action to undo
    b.engine.mark_read(&lunch(&b)).unwrap();
    assert_eq!(b.engine.undo(), Ok(None));
}

#[test]
fn what_could_not_be_undone_can_be_later() {
    let b = bench();
    b.engine.act(&[lunch(&b)], &Action::Archive).unwrap();
    b.fake.world().down = true;
    assert!(matches!(b.engine.undo(), Err(Error::Network(_))));
    b.fake.world().down = false;
    // The mail that came back is named, with the number it has now
    assert_eq!(undo(&b), [lunch(&b)]);
    holds(&b, &[("INBOX", 2)]);
}

#[test]
fn folders_kept_in_the_inbox_by_the_server() {
    let b = bench();
    { let mut w = b.fake.world(); for f in ["Sent", "Trash", "Archive"] { w.folders.remove(f); } w.folders.insert("INBOX.Trash".into(), Default::default()); }
    b.engine.sync_all();
    b.engine.act(&[lunch(&b)], &named("Work")).unwrap();
    holds(&b, &[("INBOX", 2), ("INBOX.Work", 1)]);
    assert_eq!(b.engine.open(&lunch(&b), false).unwrap().envelope.tags, ["Work"]);
}

#[test]
fn a_mail_taken_back_before_it_leaves() {
    let b = bench();
    b.engine.set_settings(Settings { undo_send_seconds: 30, ..Settings::default() }).unwrap();
    let draft = Draft { to: "ann@x.org".into(), ..b.engine.new_draft("work").unwrap() };
    let file = b.engine.save_draft(None, &draft).unwrap();
    let send = || { let (e, d, f) = (b.engine.clone(), draft.clone(), file.clone()); std::thread::spawn(move || e.send(Some(&f), &d)) };
    let sending = send();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while b.engine.undo().unwrap().is_none_or(|u| u.key != "send_undone") { assert!(std::time::Instant::now() < end); }
    assert_eq!(sending.join().unwrap(), Ok(false));
    assert!(b.fake.world().sent.is_empty() && b.engine.drafts().len() == 1);
    // The program ends: what waits leaves at once
    let sending = send();
    while !b.engine.outbox.waits() { assert!(std::time::Instant::now() < end); }
    assert!(b.engine.finish_sending());
    assert_eq!((sending.join().unwrap(), b.fake.world().sent.len(), b.engine.drafts().len()), (Ok(true), 1, 0));
    b.fake.world().down = true;
    assert!(b.engine.send(None, &draft).is_err() && !b.engine.finish_sending());
    assert_eq!(b.engine.undo(), Ok(None));
}

#[test]
fn not_a_spam() {
    let b = bench();
    b.fake.world().folders.insert("Spam".into(), Default::default());
    b.engine.sync_all();
    assert_eq!(b.engine.act(&[lunch(&b)], &Action::NotSpam), Err(Error::Config("error_not_in_spam")));
    // Moved there, the server learns it is one; taken out, that it is not
    b.engine.act(&[lunch(&b)], &Action::Move("Spam".into())).unwrap();
    assert_eq!(b.engine.act(&[one(&b, "Spam").id], &Action::NotSpam), Ok(true));
    holds(&b, &[("INBOX", 2)]);
    undo(&b);
    holds(&b, &[("INBOX", 1), ("Spam", 1)]);
    assert_eq!(b.fake.world().judged, [("INBOX".into(), true), ("Spam".into(), false), ("INBOX".into(), true)]);
    // Thrown away, it says nothing
    b.engine.act(&[one(&b, "Spam").id], &Action::Delete).unwrap();
    assert_eq!(b.fake.world().judged.len(), 3);
}

#[test]
fn filed_where_it_already_is() {
    let b = bench();
    b.engine.act(&[lunch(&b)], &named("Work")).unwrap();
    b.engine.act(&[lunch(&b)], &Action::Move("Work".into())).unwrap();
    holds(&b, &[("INBOX", 1), ("Work", 1)]);
    undo(&b);
    holds(&b, &[("INBOX", 2), ("Work", 1)]);
    // Another program erased the copy, and this one does not know yet: the mail is not lost
    b.fake.world().folders.get_mut("Work").unwrap().clear();
    b.engine.act(&[lunch(&b)], &Action::Move("Work".into())).unwrap();
    holds(&b, &[("INBOX", 1), ("Work", 1)]);
}

#[test]
fn a_tag_in_another() {
    let b = bench();
    b.engine.create_folder("work", "Clients").unwrap();
    b.engine.act(&[lunch(&b)], &named("Clients/Été")).unwrap();
    // The server writes it its way, and it is found again
    holds(&b, &[("Clients.&AMk-t&AOk-", 1), ("INBOX", 2)]);
    assert_eq!(b.engine.act(&[lunch(&b)], &named("Clients/Été")), Ok(false));
    undo(&b);
    holds(&b, &[("INBOX", 2)]);
    // Those it is in are made with it
    b.engine.create_folder("work", "A/B/C").unwrap();
    assert!(b.fake.world().folders.contains_key("A.B.C"));
    for wrong in ["", "A/", "A/*", "v1.2"] { assert_eq!(b.engine.create_folder("work", wrong), Err(Error::Config("error_tag_name")), "{wrong}"); }
}

#[test]
fn a_tag_renamed() {
    let b = bench();
    b.engine.create_folder("work", "Clients").unwrap();
    b.engine.act(&[lunch(&b)], &named("Clients/Dupont")).unwrap();
    b.engine.act(&[lunch(&b)], &Action::Move("Clients".into())).unwrap();
    let fetched = b.fake.world().fetched;
    assert_eq!(b.engine.rename_folder("work", "Clients", "Été"), Ok("&AMk-t&AOk-".into()));
    holds(&b, &[("&AMk-t&AOk-", 1), ("&AMk-t&AOk-.Dupont", 1), ("INBOX", 1)]);
    // The mails came along, and what was done to them can be undone
    assert_eq!((b.engine.mails(&folder("work", "&AMk-t&AOk-.Dupont")).unwrap().len(), b.fake.world().fetched), (1, fetched));
    undo(&b);
    holds(&b, &[("&AMk-t&AOk-.Dupont", 1), ("INBOX", 2)]);
    assert_eq!(b.engine.rename_folder("work", "&AMk-t&AOk-.Dupont", "Durand"), Ok("&AMk-t&AOk-.Durand".into()));
    assert_eq!(b.engine.rename_folder("work", "INBOX", "x"), Err(Error::Config("error_folder_fixed")));
    assert_eq!(b.engine.rename_folder("work", "&AMk-t&AOk-", "a*"), Err(Error::Config("error_tag_name")));
    b.engine.create_folder("work", "Bills").unwrap();
    assert_eq!(b.engine.rename_folder("work", "&AMk-t&AOk-", "Bills"), Err(Error::Config("error_folder_exists")));
    assert_eq!(b.engine.rename_folder("work", "Bills", "Bills"), Ok("Bills".into()));
}

#[test]
fn a_tag_deleted_keeps_its_mails() {
    let b = bench();
    b.engine.create_folder("work", "Bills/Old").unwrap();
    b.engine.act(&[lunch(&b)], &named("Bills")).unwrap();
    b.engine.act(&[all(&b)], &Action::Move("Bills".into())).unwrap();
    assert_eq!(b.engine.delete_folder("work", "Bills"), Err(Error::Config("error_folder_has_others")));
    assert_eq!(b.engine.delete_folder("work", "Trash"), Err(Error::Config("error_folder_fixed")));
    b.engine.delete_folder("work", "Bills.Old").unwrap();
    // One that came since the last look is kept too
    b.fake.world().put("Bills", message("<late@x>", "Late", "b"));
    b.engine.delete_folder("work", "Bills").unwrap();
    assert!(!b.fake.world().folders.contains_key("Bills"));
    holds(&b, &[("Archive", 2), ("INBOX", 1)]);
    undo(&b);
    assert_eq!(b.fake.world().folders["Bills"].len(), 3);
    undo(&b);
}

#[test]
fn mails_numbered_anew_are_left_alone() {
    let b = bench();
    let id = lunch(&b);
    b.engine.act(std::slice::from_ref(&id), &Action::Star(true)).unwrap();
    // The folder was made again: the number is that of another mail, and this program does not know yet
    b.fake.world().validity = 2;
    for action in [Action::Seen(true), Action::Delete, Action::Archive, Action::Move("Sent".into()), named("Work")] {
        assert_eq!(b.engine.act(std::slice::from_ref(&id), &action), Err(Error::Config("error_folder_renumbered")), "{action:?}");
    }
    assert!(b.engine.undo().is_err());
    holds(&b, &[("INBOX", 2)]);
    // Known now, the mails can be sorted again, but what was done to the others is not undone to them
    b.engine.sync_all();
    assert_eq!(b.engine.undo(), Ok(None));
    b.engine.act(&[lunch(&b)], &Action::Archive).unwrap();
    holds(&b, &[("Archive", 1), ("INBOX", 1)]);
}

#[test]
fn a_spam() {
    let b = bench();
    assert_eq!(b.engine.act(&[lunch(&b)], &Action::Spam), Err(Error::Config("error_no_junk")));
    b.fake.world().folders.insert("Spam".into(), Default::default());
    b.engine.sync_all();
    assert_eq!(b.engine.act(&[lunch(&b)], &Action::Spam), Ok(true));
    holds(&b, &[("INBOX", 1), ("Spam", 1)]);
    assert_eq!(b.fake.world().judged, [("INBOX".to_string(), true)]);
    undo(&b);
    holds(&b, &[("INBOX", 2)]);
}

#[test]
fn a_tag_put_in_another() {
    let b = bench();
    for name in ["Clients", "Été/Août"] { b.engine.create_folder("work", name).unwrap(); }
    b.engine.act(&[lunch(&b)], &Action::Move("&AMk-t&AOk-.Ao&APs-t".into())).unwrap();
    let colors = |b: &Bench| b.engine.settings().tag_colors.into_iter().map(|(t, c)| format!("{t} {c}")).collect::<Vec<_>>();
    b.engine.set_settings(Settings { tag_colors: [("Été.Août".into(), "red".into())].into(), ..b.engine.settings() }).unwrap();
    let fetched = b.fake.world().fetched;
    assert_eq!(b.engine.move_folder("work", "&AMk-t&AOk-", Some("Clients")), Ok("Clients.&AMk-t&AOk-".into()));
    // With what it holds, its mails, their undoing and its colour
    holds(&b, &[("Clients.&AMk-t&AOk-.Ao&APs-t", 1), ("INBOX", 1)]);
    assert_eq!((b.fake.world().fetched, colors(&b)), (fetched, vec!["Clients.Été.Août red".to_string()]));
    undo(&b);
    holds(&b, &[("INBOX", 2)]);
    assert_eq!(b.engine.move_folder("work", "Clients.&AMk-t&AOk-.Ao&APs-t", None), Ok("Ao&APs-t".into()));
    assert_eq!(colors(&b), ["Août red"]);
    for (name, into, wrong) in [("Clients", Some("Clients.&AMk-t&AOk-"), "error_folder_place"), ("Clients", None, "error_folder_place"), ("INBOX", Some("Clients"), "error_folder_fixed")] {
        assert_eq!(b.engine.move_folder("work", name, into), Err(Error::Config(wrong)));
    }
    b.engine.create_folder("work", "Clients/Août").unwrap();
    assert_eq!(b.engine.move_folder("work", "Ao&APs-t", Some("Clients")), Err(Error::Config("error_folder_exists")));
    b.engine.delete_folder("work", "Ao&APs-t").unwrap();
    assert!(colors(&b).is_empty());
}

#[test]
fn a_whole_folder_marked() {
    let b = bench();
    let unread = |b: &Bench| b.engine.mails(&Source::Inboxes).unwrap().iter().filter(|e| !e.flags.seen).count();
    let (all, before) = (b.engine.mails(&Source::Inboxes).unwrap().len(), unread(&b));
    assert!(before > 0);
    assert_eq!((b.engine.mark_all("work", "INBOX", true), unread(&b)), (Ok((before, true)), 0));
    assert_eq!(b.engine.mark_all("work", "INBOX", true), Ok((0, false)));
    // Those that were read before stay so when it is undone
    b.engine.undo().unwrap();
    assert_eq!(unread(&b), before);
    b.engine.mark_all("work", "INBOX", false).unwrap();
    // The server has them so too
    b.engine.sync_all();
    assert_eq!(unread(&b), all);
    assert_eq!(b.engine.mark_all("work", "Nowhere", true), Ok((0, false)));
}
