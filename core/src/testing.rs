//! Mails made up for the tests.

use crate::mail::{Address, Envelope, Flags, Mail, MailId};

pub fn envelope(uid: u32) -> Envelope {
    Envelope {
        id: MailId { account: "work".into(), folder: "INBOX".into(), uid },
        message_id: format!("m{uid}@example.org"), references: vec![],
        from: Address::new("Ann", "ann@example.org"), to: vec![Address::new("Me", "me@example.org")], cc: vec![], reply_to: vec![],
        subject: "Lunch".into(), date: 1_790_000_000, flags: Flags::default(), has_attachments: false, extract: String::new(), tags: vec![],
    }
}

pub fn mail(text: &str) -> Mail {
    Mail { envelope: envelope(1), text: text.into(), html: None, blocked_images: false, doubtful: false, attachments: vec![] }
}
