//! A message as the server gives it, read: its envelope, its text, its
//! attachments.

use mail_parser::{Address as Addresses, HeaderValue, Message, MessageParser, MimeHeaders, PartType};
use mince_core::mail::{extract, safe_file_name, Address, Attachment, Envelope, Flags, Mail, MailId};
use mince_core::preview::Preview;

use crate::{html, sender};
use std::collections::HashMap;

/// A message that can't be read at all is shown as its source.
fn read(raw: &[u8]) -> Option<Message<'_>> { MessageParser::default().parse(raw) }

/// The envelope of the message `raw`.
pub fn envelope(id: MailId, flags: Flags, raw: &[u8]) -> Envelope {
    let Some(message) = read(raw) else { return Envelope { id, flags, ..Envelope::default() } };
    let mut references = ids(message.references());
    for id in ids(message.in_reply_to()) { if !references.contains(&id) { references.push(id); } }
    Envelope {
        id, flags, references, tags: vec![],
        message_id: message.message_id().unwrap_or_default().to_string(),
        from: addresses(message.from()).into_iter().next().unwrap_or_default(),
        to: addresses(message.to()), cc: addresses(message.cc()), reply_to: addresses(message.reply_to()),
        subject: one_line(message.subject().unwrap_or_default()),
        // Without a date of its own, when the server received it
        date: message.date().cloned().or_else(|| message.received()?.date()).map_or(0, |d| d.to_timestamp()),
        has_attachments: !attached(&message).is_empty(),
        extract: extract(&text_of(&message, html_of(&message).as_deref())),
    }
}

/// The mail `envelope` of the message `raw`, to be shown; `images`: those of the Internet too.
pub fn mail(envelope: Envelope, raw: &[u8], images: bool) -> Mail {
    let Some(message) = read(raw) else {
        return Mail { envelope, text: String::from_utf8_lossy(raw).into(), html: None, blocked_images: false, doubtful: false, attachments: vec![] };
    };
    let source = html_of(&message);
    let cleaned = source.as_deref().map(|h| html::clean(h, images, inline_images(&message)));
    let attachments = attached(&message).into_iter().enumerate().map(|(i, part)| described(i, part)).collect();
    let (html, blocked_images) = cleaned.map_or((None, false), |c| (Some(c.html), c.blocked));
    Mail { envelope, text: text_of(&message, source.as_deref()), html, blocked_images, doubtful: sender::is_doubtful(&message), attachments }
}

/// Whether the sender of the message may be a false one.
pub fn is_doubtful(raw: &[u8]) -> bool { read(raw).is_some_and(|m| sender::is_doubtful(&m)) }

/// The text of the message, for the search.
pub fn text(raw: &[u8]) -> String {
    read(raw).map(|m| text_of(&m, html_of(&m).as_deref())).unwrap_or_default()
}

/// The HTML of the message as received: not to be shown, see `html::clean`.
pub fn source_html(raw: &[u8]) -> Option<String> { read(raw).and_then(|m| html_of(&m)) }

fn described(index: usize, part: &mail_parser::MessagePart) -> Attachment {
    let mime = part.content_type().map_or("application/octet-stream".into(), |c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("*")));
    Attachment { index, name: part_name(part), size: part.len(), mime }
}

/// How the attachment `index` can be shown, with its content.
pub fn to_preview(raw: &[u8], index: usize) -> Option<(Preview, Vec<u8>)> {
    let message = read(raw)?;
    let parts = attached(&message);
    let part = parts.get(index)?;
    Some((described(index, part).preview()?, part.contents().to_vec()))
}

/// The content of the attachment `index`.
pub fn attachment(raw: &[u8], index: usize) -> Option<(String, Vec<u8>)> {
    let message = read(raw)?;
    let parts = attached(&message);
    let part = parts.get(index)?;
    Some((part_name(part), match &part.body {
        PartType::Message(m) => m.raw_message().to_vec(),
        _ => part.contents().to_vec(),
    }))
}

/// The HTML written as such, not the one the parser makes from a text.
fn html_of(m: &Message) -> Option<String> {
    let parts: Vec<&str> = m.html_body.iter().filter_map(|&i| m.part(i)).filter(|p| p.is_text_html()).filter_map(|p| p.text_contents()).collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn text_of(m: &Message, html: Option<&str>) -> String {
    let parts: Vec<&str> = m.text_body.iter().filter_map(|&i| m.part(i)).filter(|p| p.is_text() && !p.is_text_html()).filter_map(|p| p.text_contents()).collect();
    let text = parts.join("\n");
    if text.trim().is_empty() && let Some(h) = html { return html::to_text(h); }
    text.replace("\r\n", "\n")
}

/// The parts that are attachments: not the images shown in the HTML.
fn attached<'a>(m: &'a Message) -> Vec<&'a mail_parser::MessagePart<'a>> {
    let html = html_of(m).unwrap_or_default();
    m.attachments().filter(|p| p.content_id().is_none_or(|id| !html.contains(&format!("cid:{id}")))).collect()
}

fn part_name(part: &mail_parser::MessagePart) -> String {
    match part.attachment_name() {
        Some(name) => safe_file_name(name),
        None if matches!(part.body, PartType::Message(_)) => "message.eml".into(),
        None => safe_file_name(""),
    }
}

/// The images of the message shown in its HTML, as `data:` addresses, by their `cid:`.
fn inline_images(m: &Message) -> HashMap<String, String> {
    m.parts.iter().filter_map(|part| {
        let mime = part.content_type().filter(|c| c.ctype().eq_ignore_ascii_case("image"))?;
        Some((part.content_id()?.to_string(), format!("data:image/{};base64,{}", mime.subtype()?, base64(part.contents()))))
    }).collect()
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| n << 8 | u32::from(chunk.get(i).copied().unwrap_or(0)));
        for i in 0..4 { out.push(if i <= chunk.len() { DIGITS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    out
}

fn ids(value: &HeaderValue) -> Vec<String> {
    value.as_text_list().unwrap_or_default().iter().map(|s| s.trim_matches(['<', '>', ' ']).to_string()).filter(|s| !s.is_empty()).collect()
}

fn addresses(list: Option<&Addresses>) -> Vec<Address> {
    list.map(|l| l.iter().filter_map(|a| Some(Address::new(&one_line(a.name().unwrap_or_default()), &one_line(a.address()?)))).collect()).unwrap_or_default()
}

/// Without line breaks nor control characters: nothing that could move the cursor of a terminal.
fn one_line(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{id, message, MIXED};

    #[test]
    fn without_a_date_when_it_was_received() {
        let raw = b"Received: from a by b; Thu, 17 Dec 2026 11:20:00 +0100\r\nSubject: x\r\n\r\nx";
        assert_eq!(envelope(id(1), Flags::default(), raw).date, 1_797_502_800);
    }

    #[test]
    fn a_plain_message() {
        let raw = message("<a@x>", "Réunion", "Bonjour\r\nAnn");
        let e = envelope(id(1), Flags::default(), &raw);
        assert_eq!((e.subject.as_str(), e.message_id.as_str(), e.from.shown(), e.has_attachments), ("Réunion", "a@x", "Ann", false));
        assert_eq!(e.date, 1_797_502_800);
        let m = mail(e, &raw, false);
        assert_eq!((m.text.as_str(), m.html, m.attachments.len()), ("Bonjour\nAnn", None, 0));
    }

    #[test]
    fn a_message_with_everything() {
        let e = envelope(id(1), Flags::default(), MIXED);
        assert_eq!(e.references, ["r1@x", "r2@x"]);
        assert_eq!(e.cc.len(), 2);
        assert!(e.has_attachments);
        let m = mail(e, MIXED, false);
        assert_eq!(m.text.trim(), "Hello");
        let html = m.html.unwrap();
        assert!(html.contains("data:image/png;base64,aGk=") && !html.contains("script") && !html.contains("tracker"), "{html}");
        assert!(m.blocked_images);
        // The image shown in the text is not an attachment
        assert_eq!(m.attachments.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["notes.txt"]);
        assert_eq!(attachment(MIXED, 0), Some(("notes.txt".into(), b"note".to_vec())));
        assert_eq!(attachment(MIXED, 1), None);
        assert!(source_html(MIXED).unwrap().contains("script"));
    }

    #[test]
    fn html_alone_has_a_text() {
        let raw = b"From: a@b.c\r\nContent-Type: text/html\r\n\r\n<p>Hi <b>you</b></p>";
        assert_eq!(text(raw).trim(), "Hi you");
    }

    #[test]
    fn broken_messages_do_not_fail() {
        for raw in [&b""[..], b"\xff\xfe\x00", b"Subject: =?utf-8?Q?a=1B[2Jb?=\r\n\r\n"] {
            let e = envelope(id(1), Flags::default(), raw);
            assert!(!e.subject.contains('\x1b'));
            mail(e, raw, false);
            text(raw);
        }
    }

    #[test]
    fn base64_written() {
        assert_eq!([base64(b""), base64(b"a"), base64(b"ab"), base64(b"abc"), base64(b"\xff\xff\xff\xff")], ["", "YQ==", "YWI=", "YWJj", "/////w=="]);
    }
}
