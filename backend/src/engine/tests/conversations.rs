//! Conversations that follow their first mail.

use super::*;

/// Answers `to`, some minutes after the mails of the bench.
fn answer(id: &str, to: &str, minute: u32) -> Vec<u8> {
    String::from_utf8(message(id, "Re: Lunch", "x")).unwrap().replacen("Subject", &format!("References: {to}\r\nSubject"), 1).replace("11:20:00", &format!("11:{minute}:00")).into_bytes()
}

fn follow(b: &Bench, on: bool) { b.engine.set_settings(Settings { tag_conversations: on, unspam_conversations: on, ..b.engine.settings() }).unwrap(); }

fn count(b: &Bench, name: &str) -> usize { b.fake.world().folders.get(name).map_or(0, |f| f.len()) }

fn tag(name: &str) -> Action { Action::Tag(name.into(), true) }

/// The inbox has the first mail and an answer; the spam, the trash and the mails sent, one each.
fn talk() -> Bench {
    let b = bench();
    for (n, name) in ["INBOX", "Spam", "Trash", "Sent"].iter().enumerate() { b.fake.world().put(name, answer(&format!("<q{n}@x>"), "<a@x>", 30 + n as u32)); }
    b.engine.sync_all();
    b
}

#[test]
fn a_tag_on_the_first_mail_goes_to_its_answers() {
    let b = talk();
    b.engine.act(&[lunch(&b)], &tag("Off")).unwrap();
    assert_eq!(count(&b, "Off"), 1);
    follow(&b, true);
    let answered = inbox(&b).into_iter().find(|e| e.subject == "Re: Lunch").unwrap().id;
    b.engine.act(&[answered], &tag("Answer")).unwrap();
    assert_eq!(count(&b, "Answer"), 1);
    // Neither the one in the spam nor the one in the trash; all undone at once
    b.engine.act(&[lunch(&b)], &tag("On")).unwrap();
    assert_eq!((count(&b, "On"), count(&b, "Spam"), count(&b, "Trash")), (3, 1, 1));
    b.engine.undo().unwrap();
    assert_eq!(count(&b, "On"), 0);
}

#[test]
fn the_first_mail_out_of_the_spam_takes_its_answers() {
    for (on, left) in [(false, 1), (true, 0)] {
        let b = bench();
        b.fake.world().put("Spam", answer("<s@x>", "<other@x>", 30));
        b.fake.world().put("Spam", answer("<t@x>", "<s@x>", 31));
        b.engine.sync_all();
        follow(&b, on);
        let first = b.engine.mails(&folder("work", "Spam")).unwrap().into_iter().find(|e| e.message_id == "s@x").unwrap().id;
        b.engine.act(&[first], &Action::NotSpam).unwrap();
        assert_eq!((count(&b, "Spam"), count(&b, "INBOX")), (left, 4 - left));
    }
}

#[test]
fn an_answer_that_arrives_follows_the_first_mail() {
    let b = talk();
    follow(&b, true);
    b.engine.act(&[lunch(&b)], &tag("Work")).unwrap();
    assert_eq!(count(&b, "Work"), 3);
    b.fake.world().put("INBOX", answer("<n1@x>", "<q0@x>", 40));
    b.fake.world().put("Spam", answer("<n2@x>", "<n1@x>", 41));
    b.fake.world().put("Spam", answer("<junk@x>", "<nobody@x>", 42));
    b.events.try_iter().count();
    b.engine.sync_all();
    // Both tagged and told; what was in the spam before stays, and so does a true spam
    assert_eq!((count(&b, "Work"), count(&b, "Spam"), count(&b, "INBOX")), (5, 2, 5));
    assert!(b.events.try_iter().any(|e| matches!(e, Event::New(m) if m.len() == 2)));
    // What the user does after is not done again
    let n2 = inbox(&b).into_iter().find(|e| e.message_id == "n2@x").unwrap().id;
    b.engine.act(&[n2], &Action::Spam).unwrap();
    b.engine.sync_all();
    assert_eq!(count(&b, "Spam"), 3);
}

#[test]
fn nothing_follows_unless_asked() {
    let b = talk();
    b.engine.act(&[lunch(&b)], &tag("Work")).unwrap();
    b.fake.world().put("Spam", answer("<n2@x>", "<a@x>", 41));
    b.engine.sync_all();
    assert_eq!((count(&b, "Work"), count(&b, "Spam")), (1, 2));
}

#[test]
fn a_first_mail_in_the_spam_or_the_trash_frees_nothing() {
    let b = talk();
    follow(&b, true);
    b.engine.act(&[lunch(&b)], &Action::Delete).unwrap();
    b.fake.world().put("Spam", answer("<n2@x>", "<a@x>", 41));
    b.engine.sync_all();
    assert_eq!(count(&b, "Spam"), 2);
}
