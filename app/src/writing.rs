//! The mails answering or sending on another, with the texts of the language in use.

use crate::dates;
use mince_backend::{Engine, Result};
use mince_core::compose::{Draft, Quoted};
use mince_core::i18n::Texts;
use mince_core::mail::{join_addresses, MailId};

pub fn reply(engine: &Engine, texts: &Texts, id: &MailId, all: bool) -> Result<Draft> {
    let mail = engine.open(id, false)?;
    engine.reply(&mail, all, &Quoted { intro: texts.get("quote_intro"), date: &dates::long(mail.envelope.date) })
}

pub fn forward(engine: &Engine, texts: &Texts, id: &MailId) -> Result<Draft> {
    let mail = engine.open(id, false)?;
    let e = &mail.envelope;
    let lines = [("field_from", e.from.to_string()), ("field_date", dates::long(e.date)), ("field_subject", e.subject.clone()), ("field_to", join_addresses(&e.to))];
    let header = lines.iter().fold(format!("---- {} ----", texts.get("forwarded")), |all, (key, value)| format!("{all}\n{}: {value}", texts.get(key)));
    engine.forward(&mail, &header)
}
