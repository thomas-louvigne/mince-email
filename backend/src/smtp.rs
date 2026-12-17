//! A draft made into a message, and sent (SMTP).

use crate::{Error, Result};
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, Message, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{SmtpTransport, Transport};
use mince_core::account::{Account, Security};
use mince_core::compose::Draft;
use mince_core::html::escape;
use mince_core::mail::Address;
use std::path::Path;

/// The message `draft` is sent as, from `account`.
pub fn message(draft: &Draft, account: &Account) -> Result<Message> {
    let people = draft.check()?;
    let mut m = Message::builder().from(mailbox(&Address::new(&account.full_name, &account.email))?).subject(draft.subject.trim()).message_id(Some(new_id(account)));
    for a in &people.to { m = m.to(mailbox(a)?); }
    for a in &people.cc { m = m.cc(mailbox(a)?); }
    for a in &people.bcc { m = m.bcc(mailbox(a)?); }
    if let Some(last) = draft.references.last() {
        m = m.in_reply_to(format!("<{last}>")).references(draft.references.iter().map(|r| format!("<{r}>")).collect::<Vec<_>>().join(" "));
    }
    let wrong = |e: lettre::error::Error| Error::Server(e.to_string());
    let (body, joined) = if draft.html { let (parts, joined) = with_images(draft)?; (Err(parts), joined) } else { (Ok(SinglePart::plain(draft.body.clone())), draft.attachments.iter().collect()) };
    if joined.is_empty() { return match body { Ok(text) => m.singlepart(text), Err(parts) => m.multipart(parts) }.map_err(wrong); }
    let mut mixed = match body { Ok(text) => MultiPart::mixed().singlepart(text), Err(parts) => MultiPart::mixed().multipart(parts) };
    for path in joined { let (name, content, mime) = file(Path::new(path))?; mixed = mixed.singlepart(Attachment::new(name).body(content, mime)); }
    m.multipart(mixed).map_err(wrong)
}

/// The text and its HTML, with the images it shows inside; the other files joined.
/// Only files the user joined are read: a text quoted from a stranger may name any.
fn with_images(draft: &Draft) -> Result<(MultiPart, Vec<&String>)> {
    let mut html = draft.to_html();
    let (mut inside, mut joined) = (vec![], vec![]);
    for path in &draft.attachments {
        let shown = format!("<img src='{}'", escape(path));
        if !html.contains(&shown) { joined.push(path); continue; }
        let id = format!("image{}", inside.len() + 1);
        html = html.replace(&shown, &format!("<img src='cid:{id}'"));
        let (_, content, mime) = file(Path::new(path))?;
        inside.push(Attachment::new_inline(id).body(content, mime));
    }
    if inside.is_empty() { return Ok((MultiPart::alternative_plain_html(draft.body.clone(), html), joined)); }
    let related = inside.into_iter().fold(MultiPart::related().singlepart(SinglePart::html(html)), MultiPart::singlepart);
    Ok((MultiPart::alternative().singlepart(SinglePart::plain(draft.body.clone())).multipart(related), joined))
}

/// A file to send: its name, what it holds and of which type.
fn file(path: &Path) -> Result<(String, Vec<u8>, ContentType)> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let content = std::fs::read(path).map_err(|e| Error::Storage(format!("{} : {e}", path.display())))?;
    let mime = match path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase().as_str() {
        "pdf" => "application/pdf", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif",
        "svg" => "image/svg+xml", "webp" => "image/webp", "avif" => "image/avif", "bmp" => "image/bmp",
        "txt" | "org" | "md" => "text/plain", "html" => "text/html", "csv" => "text/csv", "zip" => "application/zip",
        _ => "application/octet-stream",
    };
    Ok((name, content, ContentType::parse(mime).unwrap_or(ContentType::TEXT_PLAIN)))
}

fn mailbox(a: &Address) -> Result<Mailbox> {
    let email = a.email.parse().map_err(|_| Error::Draft(mince_core::compose::Problem::BadAddress(a.email.clone())))?;
    Ok(Mailbox::new((!a.name.is_empty()).then(|| a.name.clone()), email))
}

/// A new `Message-ID`, of the domain of the account: lettre's would tell the name of this computer.
fn new_id(account: &Account) -> String {
    use std::hash::{BuildHasher, Hasher};
    // Keys drawn at random by the system for each `RandomState`
    let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let domain = account.email.rsplit_once('@').map_or("localhost", |(_, d)| d);
    format!("<{:x}.{random:016x}@{domain}>", chrono::Utc::now().timestamp_micros())
}

/// The server of `account`, with its login.
fn transport(account: &Account, password: &str) -> Result<SmtpTransport> {
    let s = &account.smtp;
    if !s.is_safe() { return Err(Error::Config("account_not_encrypted")); }
    let builder = match s.security {
        Security::Tls => SmtpTransport::relay(&s.host).map_err(told)?,
        Security::StartTls => SmtpTransport::starttls_relay(&s.host).map_err(told)?,
        Security::None => SmtpTransport::builder_dangerous(&s.host),
    };
    Ok(builder.port(s.port).credentials(Credentials::new(account.login().into(), password.into())).build())
}

fn told(e: lettre::transport::smtp::Error) -> Error {
    // 535: wrong login or password
    if e.status().is_some_and(|c| c.to_string() == "535") { Error::Login(String::new()) }
    else if e.is_permanent() || e.is_transient() { Error::Server(e.to_string()) }
    else { Error::Network(e.to_string()) }
}

pub fn send(account: &Account, password: &str, message: &Message) -> Result<()> { transport(account, password)?.send(message).map(|_| ()).map_err(told) }

/// The server and the password tried, nothing sent.
pub fn check(account: &Account, password: &str) -> Result<()> {
    if transport(account, password)?.test_connection().map_err(told)? { Ok(()) } else { Err(Error::Network(account.smtp.host.clone())) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use crate::testing::id;
    use mince_core::mail::Flags;
    use mince_core::Format;

    fn account() -> Account { Account { full_name: "Zoé".into(), ..Account::guess("me@x.org") } }

    fn draft() -> Draft {
        Draft { to: "\"Lee, Ann\" <ann@x.org>".into(), bcc: "spy@x.org".into(), subject: "Été".into(), body: "*Hi*\n\n-- \nZ".into(), html: true, format: Format::Org, ..Draft::default() }
    }

    #[test]
    fn html_with_its_text() {
        let m = message(&Draft { references: vec!["a@x".into(), "b@x".into()], ..draft() }, &account()).unwrap();
        let raw = m.formatted();
        let e = parse::envelope(id(1), Flags::default(), &raw);
        assert_eq!((e.subject.as_str(), e.from.name.as_str(), e.to[0].name.as_str()), ("Été", "Zoé", "Lee, Ann"));
        assert_eq!(e.references, ["a@x", "b@x"]);
        assert!(e.message_id.ends_with("@x.org"));
        let mail = parse::mail(e, &raw, false);
        assert!(mail.html.unwrap().contains("<b>Hi</b>"));
        assert!(mail.text.starts_with("*Hi*"));
        // The blind copy is delivered, not told
        assert!(!String::from_utf8_lossy(&raw).contains("spy@x.org"));
        assert_eq!(m.envelope().to().len(), 2);
    }

    #[test]
    fn text_alone_and_attachments() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.pdf");
        std::fs::write(&path, b"PDF").unwrap();
        let d = Draft { html: false, ..draft() };
        assert_eq!(parse::source_html(&message(&d, &account()).unwrap().formatted()), None);
        for html in [true, false] {
            let d = Draft { attachments: vec![path.display().to_string()], html, ..draft() };
            let raw = message(&d, &account()).unwrap().formatted();
            assert_eq!(parse::attachment(&raw, 0), Some(("a.pdf".into(), b"PDF".to_vec())));
            assert_eq!(parse::source_html(&raw).is_some(), html);
        }
        let gone = Draft { attachments: vec!["/no/such/file".into()], ..draft() };
        assert!(matches!(message(&gone, &account()), Err(Error::Storage(_))));
    }

    #[test]
    fn images_inside_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).display().to_string();
        for name in ["my pic.png", "other.png", "a.pdf"] { std::fs::write(path(name), name).unwrap(); }
        let d = Draft { body: format!("See\n[[{}]]\n[[{}]]", path("my pic.png"), path("other.png")), attachments: vec![path("my pic.png"), path("a.pdf")], ..draft() };
        let raw = message(&d, &account()).unwrap().formatted();
        let html = parse::source_html(&raw).unwrap();
        assert!(html.contains("<img src='cid:image1'") && !html.contains("my pic.png"), "{html}");
        // Not joined by the user: not read
        assert!(!html.contains("cid:image2"));
        assert_eq!(parse::attachment(&raw, 0), Some(("a.pdf".into(), b"a.pdf".to_vec())));
        assert_eq!(parse::attachment(&raw, 1), None);
        let shown = parse::mail(parse::envelope(id(1), Flags::default(), &raw), &raw, false).html.unwrap();
        assert!(shown.contains("data:image/png;base64,"), "{shown}");
        // Without HTML, it is a file like the others
        let raw = message(&Draft { html: false, ..d }, &account()).unwrap().formatted();
        assert!(parse::attachment(&raw, 1).is_some());
    }

    #[test]
    fn refused_before_the_network() {
        assert_eq!(message(&Draft { to: String::new(), bcc: String::new(), ..draft() }, &account()).unwrap_err(), Error::Draft(mince_core::compose::Problem::NoRecipient));
        let mut a = account();
        a.smtp.security = Security::None;
        assert_eq!(send(&a, "p", &message(&draft(), &account()).unwrap()), Err(Error::Config("account_not_encrypted")));
    }

    #[test]
    fn ids_are_unique() { assert_ne!(new_id(&account()), new_id(&account())); }

    /// A server that takes one mail, its password `secret`; what it was told.
    fn server() -> (u16, std::sync::mpsc::Receiver<String>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || for mut out in listener.incoming().flatten() {
            let (mut all, mut data) = (String::new(), false);
            let _ = write!(out, "220 ready\r\n");
            for line in BufReader::new(out.try_clone().unwrap()).lines().map_while(std::result::Result::ok) {
                all.push_str(&line);
                all.push('\n');
                let answer = match line.split(' ').next().unwrap_or_default() {
                    "." if data => { data = false; "250 taken" }
                    _ if data => continue,
                    "EHLO" => "250-here\r\n250 AUTH PLAIN",
                    // \0me@x.org\0secret
                    "AUTH" if line.ends_with("AG1lQHgub3JnAHNlY3JldA==") => "235 welcome",
                    "AUTH" => "535 wrong",
                    "RCPT" if line.contains("gone@") => "550 nobody",
                    "DATA" => { data = true; "354 go on" }
                    _ => "250 ok",
                };
                let _ = write!(out, "{answer}\r\n");
            }
            let _ = tx.send(all);
        });
        (port, told)
    }

    #[test]
    fn sent_over_a_connection() {
        let (port, told) = server();
        let account = Account { smtp: mince_core::account::Server::new("127.0.0.1", port, Security::None), ..account() };
        let m = message(&Draft { body: "one\n.\ntwo".into(), html: false, ..draft() }, &account).unwrap();
        send(&account, "secret", &m).unwrap();
        let all = told.recv().unwrap();
        assert!(all.contains("RCPT TO:<ann@x.org>") && all.contains("RCPT TO:<spy@x.org>"), "{all}");
        assert!(all.contains("\n..\n"), "a dot alone does not end the mail: {all}");
        assert_eq!(send(&account, "wrong", &m), Err(Error::Login(String::new())));
        assert_eq!((check(&account, "secret"), check(&account, "wrong")), (Ok(()), Err(Error::Login(String::new()))));
        let gone = message(&Draft { to: "gone@x.org".into(), ..draft() }, &account).unwrap();
        assert!(matches!(send(&account, "secret", &gone), Err(Error::Server(_))));
        let closed = Account { smtp: mince_core::account::Server::new("127.0.0.1", 1, Security::None), ..account.clone() };
        assert!(matches!(send(&closed, "secret", &m), Err(Error::Network(_))));
        let far = Account { smtp: mince_core::account::Server::new("smtp.x.org", 25, Security::None), ..account };
        assert_eq!(send(&far, "secret", &m), Err(Error::Config("account_not_encrypted")));
    }
}
