//! The signatures in the terminal: their tab of the settings, and the one of the mail
//! being written.

use super::input::{Fields, Input};
use super::popup::{Choice, Command, Popup};
use super::settings::{Over, Panel};
use super::state::App;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::signature::{change, current, Signature};
use mince_core::Settings;

/// A signature changed, or a new one. Its lines are written `\n`.
#[derive(Clone)]
pub struct SignatureForm { was: Option<String>, pub fields: Fields }

impl SignatureForm {
    fn new(s: Option<Signature>) -> Self {
        let was = s.as_ref().map(|s| s.file.clone());
        let s = s.unwrap_or_default();
        Self { was, fields: Fields { list: vec![("signature_name", Input::from(s.label())), ("signature_text_line", Input::from(s.text.trim_end().replace('\n', "\\n")))], at: 0 } }
    }
}

impl App {
    /// The lines of their tab: the name, then the beginning of the text.
    pub fn signature_lines(&self) -> Vec<(String, String)> {
        self.engine.signatures().into_iter().map(|s| {
            let first = s.text.lines().next().unwrap_or_default();
            (s.label().to_string(), if self.settings.signature == s.file { format!("✓ {} · {first}", self.t("signature_default")) } else { first.to_string() })
        }).collect()
    }

    /// True when the settings give way to a question.
    pub fn signatures_key(&mut self, panel: &mut Panel, key: &KeyEvent) -> bool {
        let here = self.engine.signatures().into_iter().nth(panel.at);
        match (key.code, here) {
            (KeyCode::Char('a'), _) => panel.over = Some(Over::Signature(SignatureForm::new(None))),
            (KeyCode::Enter, Some(s)) => panel.over = Some(Over::Signature(SignatureForm::new(Some(s)))),
            // Chosen again: none is
            (KeyCode::Char(' '), Some(s)) => { let signature = if self.settings.signature == s.file { String::new() } else { s.file }; self.keep_settings(Settings { signature, ..self.settings.clone() }); }
            (KeyCode::Delete, Some(s)) => {
                self.popup = Some(Popup::Confirm { text: self.texts.with("signature_delete", &[("name", s.label())]), then: Command::DeleteSignature(s.file) });
                return true;
            }
            _ => {}
        }
        false
    }

    /// The form kept; it stays when it is refused.
    pub fn save_signature(&mut self, form: SignatureForm) -> Option<SignatureForm> {
        let saved = self.engine.save_signature(form.was.as_deref(), &form.fields.value(0), &form.fields.value(1).replace("\\n", "\n"));
        if self.ok(saved).is_none() { return Some(form); }
        self.load_settings();
        self.say("signature_saved");
        None
    }

    pub fn delete_signature(&mut self, file: &str) {
        let done = self.engine.delete_signature(file);
        self.ok(done);
        self.load_settings();
    }

    /// The signatures to choose from for the mail being written, the one it has ticked.
    pub fn choose_signature(&mut self) {
        let Some(c) = &self.compose else { return };
        let all = self.engine.signatures();
        if all.is_empty() { return self.error_text("no_signature", ""); }
        let body = c.editor.text();
        let here = current(&body, &all).map(|s| s.file.clone());
        let line = |label: &str, file: Option<String>| (format!("{} {label}", if here == file { "✓" } else { " " }), Command::Sign(file));
        let items = all.iter().map(|s| line(s.label(), Some(s.file.clone()))).chain([line(&self.t("signature_none"), None)]).collect();
        self.popup = Some(Popup::Choose(Choice::new(&self.t("signature"), items)));
    }

    /// The mail being written signed with the signature of `file`, or not.
    pub fn sign(&mut self, file: Option<&str>) {
        let all = self.engine.signatures();
        let text = all.iter().find(|s| Some(s.file.as_str()) == file).map(|s| s.text.as_str());
        if let Some(c) = &mut self.compose { change(&mut c.editor, &all, text); }
    }
}
