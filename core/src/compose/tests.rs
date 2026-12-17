use super::*;
use crate::testing;

const MD: Start = Start { account: "work", format: Format::Markdown, html: true, signature: "" };
const ORG: Start = Start { format: Format::Org, signature: "Me", ..MD };
const INTRO: Quoted = Quoted { intro: "On {date}, {from} wrote:", date: "Monday" };

fn me() -> Vec<String> { vec!["me@example.org".into()] }

#[test]
fn answers() {
    let mut m = testing::mail("Hello\n\nBye\n");
    m.envelope.references = vec!["m0".into()];
    m.envelope.cc = vec![Address::new("Bob", "bob@b.org"), Address::new("", "ANN@example.org")];
    let d = Draft::reply(MD, &m, false, &me(), &INTRO);
    assert_eq!((d.to.as_str(), d.cc.as_str(), d.subject.as_str()), ("Ann <ann@example.org>", "", "Re: Lunch"));
    assert_eq!(d.references, ["m0", "m1@example.org"]);
    assert_eq!(d.body, "\n\nOn Monday, Ann wrote:\n> Hello\n>\n> Bye\n");
    // To everyone: neither me nor the sender twice
    assert_eq!(Draft::reply(MD, &m, true, &me(), &INTRO).cc, "Bob <bob@b.org>");
    let d = Draft::reply(ORG, &m, false, &me(), &INTRO);
    assert_eq!(d.body, "\n\nOn Monday, Ann wrote:\n#+begin_quote\nHello\n\nBye\n#+end_quote\n\n\n-- \nMe\n");
}

#[test]
fn answers_go_where_asked() {
    let mut m = testing::mail("x");
    m.envelope.reply_to = vec![Address::new("", "list@l.org")];
    assert_eq!(Draft::reply(MD, &m, false, &me(), &INTRO).to, "list@l.org");
    // My own mail: on to the same people
    m.envelope.reply_to = vec![];
    (m.envelope.from, m.envelope.to) = (Address::new("Me", "Me@example.org"), vec![Address::new("", "ann@example.org")]);
    assert_eq!(Draft::reply(MD, &m, false, &me(), &INTRO).to, "ann@example.org");
}

#[test]
fn forwards() {
    let d = Draft::forward(ORG, &testing::mail("* one\n"), "---- Ann ----");
    assert_eq!((d.to.as_str(), d.subject.as_str()), ("", "Fwd: Lunch"));
    assert_eq!(d.body, "\n\n-- \nMe\n\n\n---- Ann ----\n\n- one\n");
}

#[test]
fn one_prefix_on_subjects() {
    for s in ["Lunch", "Re: Lunch", "RE : Re: Lunch", "TR: Réf: Lunch"] { assert_eq!(prefixed("Re: ", s), "Re: Lunch", "{s}"); }
    assert_eq!(prefixed("Re: ", "Project: start"), "Re: Project: start");
}

#[test]
fn checked_before_sending() {
    let mut d = Draft::new(MD);
    assert_eq!(d.check(), Err(Problem::NoRecipient));
    d.bcc = "c@c.org".into();
    assert_eq!(d.check().unwrap().bcc, [Address::new("", "c@c.org")]);
    d.to = "nobody".into();
    assert_eq!(d.check(), Err(Problem::BadAddress("nobody".into())));
}

#[test]
fn foreign_text_is_not_org_syntax() {
    let out = literal("* a\n** b\n#+begin_src\n*bold*\nplain", Format::Org);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!((lines[0], lines[1], lines[3], lines[4]), ("- a", " ** b", "*bold*", "plain"));
    assert!(!lines[2].trim_start().starts_with("#+"));
    assert!(crate::export::html(&out, Format::Org).contains("begin_src"));
    assert_eq!(literal("* a", Format::Markdown), "* a");
}

#[test]
fn sent_as_html() {
    let d = Draft { body: "*Hi* <b>".into(), format: Format::Org, ..Draft::default() };
    assert!(d.to_html().contains("<p><b>Hi</b> &lt;b&gt;</p>"), "{}", d.to_html());
}

#[test]
fn a_new_mail_has_the_signature() {
    assert_eq!(Draft::new(ORG).body, "\n\n-- \nMe\n");
    let d = Draft::new(MD);
    assert_eq!((d.body.as_str(), d.account.as_str(), d.html), ("", "work", true));
}
