//! The tab of the contacts in the terminal: their list, the one of the cursor, and
//! the forms over them.

use super::input::{self, Input};
use super::keys;
use super::popup::{Choice, Command, Popup};
use super::settings::{Over, Panel, Tab};
use super::state::App;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::contact::{Book, CardServer, Contact, ContactId, Contacts, Typed};
use mince_core::keybindings::{ContactAction, Place, Resolution};
use mince_core::tabs::Kind;

/// What a form is about.
#[derive(Clone)]
pub enum About {
    Server,
    /// A contact; none for a new one, then the books it can go to and the one chosen.
    Contact(Option<ContactId>, Vec<Book>, usize),
}

/// Lines to fill, by the key of their names.
#[derive(Clone)]
pub struct Form { pub about: About, pub fields: Vec<(&'static str, Input)>, pub at: usize }

const PASSWORD: [&str; 2] = ["contacts_password", "contacts_password_kept"];
const BOOK: &str = "contact_book";

impl Form {
    fn new(about: About, fields: &[(&'static str, &str)]) -> Self { Self { about, fields: fields.iter().map(|(k, v)| (*k, Input::from(*v))).collect(), at: 0 } }

    /// The field `i` as it is drawn: not the password.
    pub fn shown(&self, i: usize) -> Input {
        let (key, field) = &self.fields[i];
        if PASSWORD.contains(key) { Input::new("•".repeat(field.value().chars().count())).with_cursor(field.cursor()) } else { field.clone() }
    }

    fn value(&self, i: usize) -> String { self.fields.get(i).map(|(_, f)| f.value().to_string()).unwrap_or_default() }

    pub fn paste(&mut self, text: &str) { if self.fields[self.at].0 != BOOK { input::paste(&mut self.fields[self.at].1, text); } }

    pub fn key(&mut self, key: &KeyEvent) {
        let last = self.fields.len() - 1;
        match key.code {
            KeyCode::Enter | KeyCode::Down | KeyCode::Tab => self.at = (self.at + 1).min(last),
            KeyCode::Up | KeyCode::BackTab => self.at = self.at.saturating_sub(1),
            _ => match (&mut self.about, &mut self.fields[self.at]) {
                (About::Contact(_, books, chosen), (BOOK, field)) => if matches!(key.code, KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right) {
                    *chosen = (*chosen + 1) % books.len();
                    *field = Input::from(books[*chosen].name.as_str());
                },
                (_, (_, field)) => input::press(field, key),
            },
        }
    }

    /// A note has several lines, a field one: they are written `\n`.
    fn typed(&self) -> Typed {
        let v = |i| self.value(i);
        Typed { first: v(0), last: v(1), organization: v(2), emails: v(3), phones: v(4), note: v(5).replace("\\n", "\n") }
    }
}

/// What the tab shows, kept while another is in front.
#[derive(Default)]
pub struct Cards {
    pub data: Contacts,
    pub filter: Input,
    /// The filter has the keys.
    pub finding: bool,
    pub at: usize,
    pub form: Option<Form>,
    /// What a form asks is being done.
    busy: bool,
    /// The login of the mails was tried: once is enough.
    tried: bool,
}

impl Cards {
    /// The contacts of the filter.
    pub fn found(&self) -> Vec<&Contact> { self.data.all.iter().filter(|c| c.fits(self.filter.value())).collect() }

    pub fn current(&self) -> Option<&Contact> { self.found().get(self.at).copied() }

    fn select(&mut self, id: &ContactId) { if let Some(at) = self.found().iter().position(|c| c.id == *id) { self.at = at; } }

    pub fn paste(&mut self, text: &str) {
        match &mut self.form { Some(f) => f.paste(text), None if self.finding => input::paste(&mut self.filter, text), None => {} }
    }
}

impl App {
    pub fn in_contacts(&self) -> bool { *self.tabs.kind() == Kind::Contacts }

    pub fn open_contacts(&mut self) {
        self.load_contacts();
        let there = self.tabs.kinds().position(|k| *k == Kind::Contacts);
        let at = there.unwrap_or_else(|| self.tabs.add(Kind::Contacts, None));
        if at != self.tabs.at() { self.go_tab(at); }
        if !self.cards.data.server.is_set() && !std::mem::replace(&mut self.cards.tried, true) {
            self.say("contacts_connecting");
            self.job(|e| e.find_contacts(None), |app, r| match r {
                Ok(Some(count)) => app.contacts_here(count),
                _ => { app.say("contacts_not_found"); app.status.1 = true; }
            });
        }
    }

    /// A server just connected.
    pub fn contacts_here(&mut self, count: usize) {
        self.load_settings();
        self.load_contacts();
        self.say_with("contacts_connected", &[("count", &count.to_string())]);
    }

    /// The form of the server, over the accounts of the settings.
    pub fn open_server_form(&mut self) {
        let server = self.settings.contacts.clone();
        let known = server.is_set();
        let server = if known { server } else { CardServer::guess(&self.engine.accounts()) };
        let form = Form::new(About::Server, &[("contacts_url", &server.url), ("contacts_login", &server.login), (PASSWORD[usize::from(known)], "")]);
        self.show_server_form(form);
    }

    fn show_server_form(&mut self, form: Form) {
        self.open_settings();
        self.popup = Some(Popup::Settings(Box::new(Panel { tab: Tab::Accounts, at: self.engine.accounts().len(), over: Some(Over::Contacts(form)) })));
    }

    /// The server of the form tried in the background; the form comes back when it fails.
    pub fn save_server(&mut self, form: Form) {
        let (server, password) = (CardServer::typed(&form.value(0), &form.value(1)), form.value(2));
        self.say("contacts_connecting");
        self.job(move |e| e.connect_contacts(server, &password), move |app, r| match r {
            Ok(count) if app.engine.settings().contacts.is_set() => app.contacts_here(count),
            Ok(_) => { app.load_settings(); app.load_contacts(); app.say("contacts_disconnected"); }
            Err(e) => { app.error(&e); app.show_server_form(form); }
        });
    }

    /// The contacts of the cache read again, the cursor on the same one.
    pub fn load_contacts(&mut self) {
        let here = self.cards.current().map(|c| c.id.clone());
        let read = self.engine.contacts();
        if let Some(data) = self.ok(read) { self.cards.data = data; }
        self.cards.at = self.cards.at.min(self.cards.found().len().saturating_sub(1));
        if let Some(id) = here { self.cards.select(&id); }
    }

    pub fn contacts_key(&mut self, key: &KeyEvent) {
        if let Some(form) = &mut self.cards.form {
            match key.code {
                KeyCode::Esc => self.cards.form = None,
                KeyCode::Enter if form.at + 1 == form.fields.len() => self.save_form(),
                _ => form.key(key),
            }
            return;
        }
        if self.cards.finding {
            match key.code {
                KeyCode::Esc => { self.cards.finding = false; self.cards.filter = Input::default(); }
                KeyCode::Enter | KeyCode::Down | KeyCode::Tab => self.cards.finding = false,
                _ => { input::press(&mut self.cards.filter, key); self.cards.at = 0; }
            }
            return;
        }
        let Some(token) = keys::token(key) else { return };
        match self.chord.step(&self.kb, Place::TOGETHER[3], &token) {
            Resolution::Action(place, id) => {
                self.status = Default::default();
                if place == Place::Contacts { if let Some(a) = ContactAction::from_id(&id) { self.contact_action(a); } }
                else if let Some(a) = mince_core::keybindings::AppAction::from_id(&id) { self.app_action(a); }
            }
            Resolution::Pending(keys) => self.status = (format!("{keys} …"), false),
            Resolution::Aborted => self.status = Default::default(),
            Resolution::None => match key.code {
                KeyCode::Esc if !self.cards.filter.value().is_empty() => self.cards.filter = Input::default(),
                KeyCode::Esc => self.close_tab(),
                KeyCode::PageDown => self.step_contact(10),
                KeyCode::PageUp => self.step_contact(-10),
                _ => {}
            },
        }
    }

    fn step_contact(&mut self, n: isize) {
        let last = self.cards.found().len().saturating_sub(1) as isize;
        self.cards.at = (self.cards.at as isize).saturating_add(n).clamp(0, last) as usize;
    }

    pub fn contact_action(&mut self, action: ContactAction) {
        let here = self.cards.current().cloned();
        let connected = self.cards.data.server.is_set();
        match action {
            ContactAction::Next => self.step_contact(1),
            ContactAction::Previous => self.step_contact(-1),
            ContactAction::First => self.step_contact(isize::MIN),
            ContactAction::Last => self.step_contact(isize::MAX),
            ContactAction::Find => self.cards.finding = true,
            ContactAction::Write => if let Some(c) = here { self.write_to(&c); },
            ContactAction::New if connected => {
                let books: Vec<Book> = self.cards.data.writable().into_iter().cloned().collect();
                let Some(first) = books.first().map(|b| b.name.clone()) else { return self.error_text("error_book_locked", "") };
                let several = books.len() > 1;
                let mut form = contact_form(About::Contact(None, books, 0), &Typed::default());
                if several { form.fields.push((BOOK, Input::from(first))); }
                self.cards.form = Some(form);
            }
            ContactAction::New | ContactAction::Server => self.open_server_form(),
            ContactAction::Edit => if let Some(c) = here { self.cards.form = Some(contact_form(About::Contact(Some(c.id.clone()), vec![], 0), &Typed::of(&c))); },
            ContactAction::Delete => if let Some(c) = here { self.popup = Some(Popup::Confirm { text: self.texts.with("contact_delete", &[("name", c.shown())]), then: Command::DeleteContact(c.id) }); },
        }
    }

    /// A mail to `contact`, to one of its addresses when it has several.
    fn write_to(&mut self, contact: &Contact) {
        match contact.emails.as_slice() {
            [] => self.error_text("error_contact_no_email", ""),
            [one] => self.write_mail_to(&contact.recipient(&one.value)),
            several => {
                let items = several.iter().map(|e| (e.value.clone(), Command::WriteTo(contact.recipient(&e.value)))).collect();
                self.popup = Some(Popup::Choose(Choice::new(&self.t("action_write_to_contact"), items)));
            }
        }
    }

    pub fn write_mail_to(&mut self, recipient: &str) {
        let draft = self.engine.new_draft(&self.account());
        if let Some(d) = self.ok(draft) { self.compose(mince_core::compose::Draft { to: recipient.into(), ..d }, None); }
    }

    pub fn sync_contacts(&mut self) {
        self.say("contacts_connecting");
        self.job(|e| e.sync_contacts(), |app, r| if app.ok(r).is_some() { app.say("contacts_synced"); });
    }

    pub fn delete_contact(&mut self, id: ContactId) {
        self.job(move |e| e.delete_contact(&id), |app, r| if app.ok(r).is_some() { app.say("contact_deleted"); app.load_contacts(); });
    }

    /// The form done in the background; it stays until that worked.
    fn save_form(&mut self) {
        let Some(form) = self.cards.form.clone().filter(|_| !self.cards.busy) else { return };
        self.cards.busy = true;
        match &form.about {
            About::Server => {}
            About::Contact(id, books, chosen) => {
                let (id, book, typed) = (id.clone(), books.get(*chosen).map(|b| b.url.clone()).unwrap_or_default(), form.typed());
                self.job(move |e| e.save_contact(id.as_ref(), &book, &typed), |app, r| if let Some(id) = app.form_done(r) {
                    app.say("contact_saved");
                    app.load_contacts();
                    app.cards.select(&id);
                });
            }
        }
    }

    fn form_done<T>(&mut self, r: mince_backend::Result<T>) -> Option<T> {
        self.cards.busy = false;
        let done = self.ok(r);
        if done.is_some() { self.cards.form = None; }
        done
    }
}

fn contact_form(about: About, t: &Typed) -> Form {
    Form::new(about, &[("contact_first", &t.first), ("contact_last", &t.last), ("contact_organization", &t.organization), ("contact_emails", &t.emails), ("contact_phones", &t.phones), ("contact_note", &t.note.replace('\n', "\\n"))])
}
