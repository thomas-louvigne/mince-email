//! The notifications of the desktop.

use mince_core::i18n::Texts;
use mince_core::mail::Envelope;

/// The title and the text telling new mails.
pub fn news(texts: &Texts, mails: &[Envelope]) -> (String, String) {
    match mails {
        [one] => (one.from.shown().into(), one.subject.clone()),
        many => ("Mince Email".into(), texts.with("new_mails", &[("count", &many.len().to_string())])),
    }
}

/// A notification shown, if the desktop has any.
pub fn show(title: &str, body: &str) {
    // Some desktops read it as HTML: what a stranger wrote is text
    let (title, body) = (title.to_string(), mince_core::html::escape(body));
    std::thread::spawn(move || { let _ = notify_rust::Notification::new().appname("Mince Email").summary(&title).body(&body).show(); });
}

#[cfg(test)]
#[test]
fn one_mail_or_many() {
    let one = Envelope { subject: "Hi".into(), from: mince_core::mail::Address::new("Ann", "a@x"), ..Envelope::default() };
    assert_eq!(news(&Texts::default(), std::slice::from_ref(&one)), ("Ann".into(), "Hi".into()));
    assert!(news(&Texts::default(), &[one.clone(), one]).1.contains('2'));
}
