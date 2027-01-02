//! The rules, on the mails that arrive and on a folder.

use super::*;
use mince_core::wire::ConfigFile;

fn write_rules(b: &Bench, text: &str) {
    let was = b.engine.read_file(ConfigFile::Rules, "").unwrap().1;
    b.engine.save_file(ConfigFile::Rules, &was, text).unwrap();
}

fn arrives(b: &Bench, id: &str, subject: &str) { b.fake.world().put("INBOX", message(&format!("<{id}@x>"), subject, "Hi")); }

fn subjects(b: &Bench, name: &str) -> Vec<String> {
    let mut all: Vec<String> = b.engine.mails(&folder("work", name)).unwrap().into_iter().map(|e| e.subject).collect();
    all.sort();
    all
}

fn told(b: &Bench) -> (Vec<String>, Vec<Error>) {
    let (mut new, mut failed) = (vec![], vec![]);
    for e in b.events.try_iter() { match e { Event::New(m) => new.extend(m.into_iter().map(|e| e.subject)), Event::Failed(_, e) => failed.push(e), _ => {} } }
    (new, failed)
}

#[test]
fn mails_that_arrive_follow_them() {
    let b = bench();
    write_rules(&b, "- when: objet:facture\n  do: [{tag: Bills}, {move: Clients/Dupont}, read]\n- when: objet:promo\n  do: delete\n- when: objet:lunch\n  do: delete\n- when: -objet:facture\n  do: star");
    // Those there before are left alone
    b.engine.sync_all();
    assert_eq!(subjects(&b, "INBOX"), ["All", "Lunch"]);
    told(&b);
    for (id, subject) in [("f", "Facture"), ("p", "Promo"), ("o", "Other")] { arrives(&b, id, subject); }
    b.engine.sync_all();
    assert_eq!((subjects(&b, "INBOX"), subjects(&b, "Trash")), (vec!["All".into(), "Lunch".into(), "Other".into()], vec!["Promo".to_string()]));
    assert_eq!((subjects(&b, "Bills"), subjects(&b, "Clients.Dupont")), (vec!["Facture".to_string()], vec!["Facture".to_string()]));
    let filed = b.engine.mails(&folder("work", "Clients.Dupont")).unwrap().remove(0);
    assert!(filed.flags.seen && inbox(&b).iter().all(|e| e.flags.starred == (e.subject == "Other")));
    // Only what stays unread is news
    assert_eq!(told(&b), (vec!["Other".to_string()], vec![]));
}

#[test]
fn a_mail_put_back_stays() {
    let b = bench();
    write_rules(&b, "- when: objet:facture\n  do: archive");
    arrives(&b, "f", "Facture");
    b.engine.sync_all();
    let filed = b.engine.mails(&folder("work", "Archive")).unwrap().remove(0).id;
    b.engine.act(&[filed], &Action::Move("INBOX".into())).unwrap();
    for _ in 0..2 { b.engine.sync_all(); }
    assert_eq!((subjects(&b, "INBOX").len(), subjects(&b, "Archive").len()), (3, 0));
    // By another program too
    let uid = inbox(&b).into_iter().find(|e| e.subject == "Facture").unwrap().id.uid;
    { let mut w = b.fake.world(); let m = w.folders.get_mut("INBOX").unwrap().remove(&uid).unwrap(); w.folders.get_mut("INBOX").unwrap().insert(uid + 5, m); }
    b.engine.sync_all();
    assert_eq!(subjects(&b, "INBOX").len(), 3);
}

#[test]
fn an_inbox_emptied_by_them_still_receives() {
    let b = bench();
    write_rules(&b, "- when: de:ann\n  do: archive");
    assert_eq!(b.engine.apply_rules("work", "INBOX"), Ok((2, true)));
    b.engine.sync_all();
    for n in 0..2 {
        arrives(&b, &format!("n{n}"), "New");
        b.engine.sync_all();
        assert_eq!((subjects(&b, "INBOX").len(), subjects(&b, "Archive").len()), (0, 3 + n));
    }
}

#[test]
fn those_that_could_not_wait_for_the_next_time() {
    let b = bench();
    b.engine.sync_all();
    arrives(&b, "f", "Facture");
    // The file is wrong: it is told, and nothing is lost
    let path = b.engine.file_to_edit(ConfigFile::Rules, "").unwrap();
    std::fs::write(&path, "- when: form:x\n  do: delete").unwrap();
    told(&b);
    b.engine.sync_all();
    let (new, failed) = told(&b);
    assert_eq!(new, ["Facture"]);
    assert!(matches!(&failed[..], [Error::Storage(e)] if e.contains("form:x")));
    std::fs::write(&path, "- when: objet:facture\n  do: archive").unwrap();
    // The network is gone once the mail is here
    b.fake.world().down = true;
    assert!(b.engine.rule_arrivals("work"));
    assert!(matches!(&told(&b).1[..], [Error::Network(_)]));
    b.fake.world().down = false;
    b.engine.sync_all();
    assert_eq!(subjects(&b, "Archive"), ["Facture"]);
}

#[test]
fn what_is_refused_keeps_the_mail_where_it_is() {
    let b = bench();
    // No folder of spam, and a name that can't be one
    write_rules(&b, "- when: objet:facture\n  do: [{tag: 'a*b'}, archive]\n- when: objet:promo\n  do: archive");
    b.engine.sync_all();
    arrives(&b, "f", "Facture");
    arrives(&b, "p", "Promo");
    told(&b);
    b.engine.sync_all();
    assert_eq!((subjects(&b, "INBOX"), subjects(&b, "Archive")), (vec!["All".into(), "Facture".into(), "Lunch".into()], vec!["Promo".to_string()]));
    assert_eq!(told(&b).1, [Error::Config("error_tag_name")]);
    // Told once
    b.engine.sync_all();
    assert_eq!(told(&b).1, []);
}

#[test]
fn applied_to_a_folder_and_undone() {
    let b = bench();
    assert_eq!(b.engine.apply_rules("work", "INBOX"), Ok((0, false)));
    write_rules(&b, "- when: [objet:lunch, objet:nothing]\n  do: [read, star, {tag: Food}, {move: Kept}]\n- when: objet:all\n  do: read\n  enabled: false");
    assert_eq!(b.engine.apply_rules("work", "INBOX"), Ok((1, true)));
    assert_eq!((subjects(&b, "INBOX"), subjects(&b, "Kept"), subjects(&b, "Food")), (vec!["All".to_string()], vec!["Lunch".to_string()], vec!["Lunch".to_string()]));
    b.engine.undo().unwrap();
    let back = inbox(&b).into_iter().find(|e| e.subject == "Lunch").unwrap();
    assert!(!back.flags.seen && !back.flags.starred && back.tags.is_empty(), "{back:?}");
    assert_eq!(subjects(&b, "Kept").len() + subjects(&b, "Food").len(), 0);
    for name in ["Trash", "Food", "Nowhere"] { assert_eq!(b.engine.apply_rules("work", name), Err(Error::Config("error_rules_folder"))); }
}

#[test]
fn a_regular_expression() {
    let b = bench();
    write_rules(&b, r"- when: 'objet:/^\[SPAM\]/'
  do: delete");
    b.engine.sync_all();
    for (id, subject) in [("s", "[SPAM] Win"), ("r", "Re: [SPAM] Win"), ("t", "Spam")] { arrives(&b, id, subject); }
    b.engine.sync_all();
    assert_eq!((subjects(&b, "INBOX"), subjects(&b, "Trash")), (vec!["All".into(), "Lunch".into(), "Re: [SPAM] Win".into(), "Spam".into()], vec!["[SPAM] Win".to_string()]));
}
