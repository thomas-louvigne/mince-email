//! The connections tried from the forms of the servers, and what is drawn of them.

use super::{Over, Panel};
use crate::tui::popup::Popup;
use crate::tui::state::App;
use mince_backend::{Engine, Error};

/// What each server tried said: none without an answer yet.
pub type Tried = Vec<(&'static str, Option<Result<(), String>>)>;

impl Panel {
    /// What the form has, to know whether it changed.
    fn typed(&self) -> Vec<String> {
        let fields = match &self.over { Some(Over::Account(f)) => &f.fields, Some(Over::Contacts(f)) => &f.fields.list, _ => return vec![] };
        fields.iter().map(|(_, f)| f.value().to_string()).collect()
    }
}

impl App {
    pub fn try_connections(&mut self, panel: &mut Panel) {
        panel.tried.clear();
        match &panel.over {
            Some(Over::Account(form)) => {
                let (was, account, password) = form.read();
                for &service in account.services() {
                    let (was, account, password) = (was.clone(), account.clone(), password.clone());
                    self.try_one(panel, service.name(), move |e| e.test_account(service, was.as_deref(), &account, &password));
                }
            }
            Some(Over::Contacts(form)) => { let (server, password) = form.read(); self.try_one(panel, "CardDAV", move |e| e.test_contacts(&server, &password)); }
            _ => {}
        }
    }

    fn try_one(&mut self, panel: &mut Panel, name: &'static str, work: impl FnOnce(&Engine) -> Result<(), Error> + Send + 'static) {
        panel.tried.push((name, None));
        let typed = panel.typed();
        self.job(work, move |app, r| {
            let said = r.map_err(|e| { let (key, detail) = e.text(); app.texts.with(key, &[("detail", detail)]) });
            let Some(Popup::Settings(panel)) = &mut app.popup else { return };
            if panel.typed() != typed { return; }
            if let Some(t) = panel.tried.iter_mut().find(|t| t.0 == name) { t.1 = Some(said); }
        });
    }
}
