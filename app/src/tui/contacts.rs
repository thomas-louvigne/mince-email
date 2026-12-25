//! The tab of the contacts in the terminal: their list, the one of the cursor, and
//! the forms over them.

mod import;

use super::input::{self, Fields, Input};
use super::keys;
use super::names::{Names, Pressed};
use super::popup::{Choice, Command, Popup};
use super::state::App;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::contact::label_field::{completed, suggestions};
use mince_core::contact::labels::{grouped, place, plain, Row, Spot};
use mince_core::contact::{Book, Contact, ContactId, Contacts, Place as Postal, Typed};
use mince_core::keybindings::{ContactAction, Place, Resolution};
use mince_core::tabs::Kind;
use std::collections::BTreeSet;

/// A contact changed, or a new one with the books it can go to and the one chosen.
#[derive(Clone)]
pub struct ContactForm { pub id: Option<ContactId>, books: Vec<Book>, chosen: usize, pub fields: Fields, pub names: Names }

const BOOK: &str = "contact_book";
const NOTE: &str = "contact_note";
const LABELS: &str = "contact_labels_typed";

impl ContactForm {
    fn new(id: Option<ContactId>, books: Vec<Book>, t: &Typed) -> Self {
        let mut fields = Fields::new(&[("contact_first", &t.first), ("contact_last", &t.last), ("contact_nickname", &t.nickname), ("contact_organization", &t.organization), ("contact_job", &t.job), ("contact_emails", &t.emails), ("contact_phones", &t.phones), ("contact_websites", &t.websites), ("contact_birthday_typed", &t.birthday), (LABELS, &t.labels)]);
        // An empty address after the others is one more
        for p in t.places.iter().chain([&Postal::default()]) { fields.list.extend(Postal::NAMES.into_iter().zip(p.parts()).map(|(k, v)| (k, Input::from(v)))); }
        fields.list.push((NOTE, Input::from(t.note.replace('\n', "\\n"))));
        if let [first, _, ..] = books.as_slice() { fields.list.push((BOOK, Input::from(first.name.as_str()))); }
        Self { id, books, chosen: 0, fields, names: Names::default() }
    }

    pub fn paste(&mut self, text: &str) {
        self.names = Names::default();
        if self.fields.list[self.fields.at].0 != BOOK { self.fields.paste(text); }
    }

    /// A key, the labels of `all` proposed under theirs.
    pub fn key(&mut self, key: &KeyEvent, all: &[Contact]) {
        let field = self.fields.at;
        if self.fields.list[field].0 == LABELS {
            if self.names.is_shown(field) {
                match self.names.key(key) {
                    Pressed::Not => {}
                    Pressed::Done => return,
                    Pressed::Taken { name, then } => {
                        self.fields.list[field].1 = completed(&self.fields.value(field), &name).into();
                        if !then { return; }
                    }
                }
            }
            self.names = Names::default();
            let before = self.fields.value(field);
            self.fields.key(key);
            let now = self.fields.value(field);
            // None chosen: a new label may begin like another
            if self.fields.at == field && now != before { self.names = Names { field, list: suggestions(all, &now), at: None }; }
            return;
        }
        if self.fields.list[self.fields.at].0 != BOOK { return self.fields.key(key); }
        if self.fields.step(key) || !matches!(key.code, KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right) { return; }
        self.chosen = (self.chosen + 1) % self.books.len();
        self.fields.list[self.fields.at].1 = Input::from(self.books[self.chosen].name.as_str());
    }

    /// A note has several lines, a field one: they are written `\n`.
    fn typed(&self) -> Typed {
        let v = |i| self.fields.value(i);
        let own = self.fields.list.iter().filter(|(k, _)| Postal::NAMES.contains(k)).map(|(_, f)| f.value()).collect::<Vec<_>>();
        let places = own.chunks(Postal::NAMES.len()).map(|c| { let mut p = Postal::default(); for (part, v) in p.parts_mut().into_iter().zip(c) { *part = v.to_string(); } p }).collect();
        let note = self.fields.list.iter().find(|(k, _)| *k == NOTE).map(|(_, f)| f.value().replace("\\n", "\n")).unwrap_or_default();
        Typed { first: v(0), last: v(1), nickname: v(2), organization: v(3), job: v(4), emails: v(5), phones: v(6), websites: v(7), birthday: v(8), labels: v(9), places, note }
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
    /// The contacts are under their labels, those of `open` shown.
    pub by_label: bool,
    pub open: BTreeSet<String>,
    pub form: Option<ContactForm>,
    /// A file is being imported: its progress is told.
    pub importing: bool,
    /// What a form asks is being done.
    busy: bool,
    /// The login of the mails was tried: once is enough.
    tried: bool,
}

impl Cards {
    /// The contacts of the filter.
    pub fn found(&self) -> Vec<&Contact> { self.data.all.iter().filter(|c| c.fits(self.filter.value())).collect() }

    fn filtered(&self) -> bool { !self.filter.value().is_empty() }

    /// The lines of the list: every label is open when some contacts are looked for.
    pub fn rows(&self) -> Vec<Row<&Contact>> {
        let found = self.found();
        if self.by_label { grouped(&found, (!self.filtered()).then_some(&self.open)) } else { plain(&found) }
    }

    pub fn current(&self) -> Option<&Contact> { match self.rows().get(self.at) { Some(Row::Contact { contact, .. }) => Some(*contact), _ => None } }

    fn spot(&self) -> Option<Spot> { self.rows().get(self.at).map(Row::spot) }

    fn select(&mut self, spot: Option<&Spot>) { self.at = place(&self.rows(), spot, self.filtered()); }

    /// The contact just saved, its labels open.
    fn show(&mut self, id: ContactId) {
        if let Some(c) = self.data.all.iter().find(|c| c.id == id) { self.open.insert(c.labels.first().cloned().unwrap_or_default()); }
        self.select(Some(&(String::new(), Some(id))));
    }

    /// The label under the cursor folded or opened; false on a contact.
    fn turn(&mut self) -> bool {
        let Some((label, None)) = self.spot() else { return false };
        if !self.filtered() && !self.open.remove(&label) { self.open.insert(label); }
        true
    }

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

    /// The contacts of the cache read again, the cursor on the same one.
    pub fn load_contacts(&mut self) {
        let here = self.cards.spot();
        let read = self.engine.contacts();
        if let Some(data) = self.ok(read) { self.cards.data = data; }
        self.cards.by_label = self.settings.contacts_by_label;
        self.cards.select(here.as_ref());
    }

    pub fn contacts_key(&mut self, key: &KeyEvent) {
        if let Some(form) = &mut self.cards.form {
            match key.code {
                KeyCode::Esc if !form.names.is_shown(form.fields.at) => self.cards.form = None,
                KeyCode::Enter if form.fields.on_last() => self.save_form(),
                _ => form.key(key, &self.cards.data.all),
            }
            return;
        }
        if self.cards.finding {
            match key.code {
                KeyCode::Esc => { self.cards.finding = false; self.unfilter(); }
                KeyCode::Enter | KeyCode::Down | KeyCode::Tab => self.cards.finding = false,
                _ => { input::press(&mut self.cards.filter, key); self.cards.select(None); }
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
                KeyCode::Esc if self.cards.filtered() => self.unfilter(),
                KeyCode::Esc => self.close_tab(),
                KeyCode::PageDown => self.step_contact(10),
                KeyCode::PageUp => self.step_contact(-10),
                _ => {}
            },
        }
    }

    /// All the contacts again, the cursor on the same one.
    fn unfilter(&mut self) {
        let here = self.cards.spot();
        self.cards.filter = Input::default();
        self.cards.select(here.as_ref());
    }

    fn step_contact(&mut self, n: isize) {
        let last = self.cards.rows().len().saturating_sub(1) as isize;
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
            ContactAction::Write if self.cards.turn() => {}
            ContactAction::Write => if let Some(c) = here { self.write_to(&c); },
            ContactAction::ByLabel => {
                let (s, here) = (self.settings.clone(), self.cards.spot());
                self.keep_settings(mince_core::Settings { contacts_by_label: !s.contacts_by_label, ..s });
                self.cards.by_label = self.settings.contacts_by_label;
                // Under the labels, from the first one
                self.cards.select(here.filter(|_| !self.cards.by_label).as_ref());
            }
            ContactAction::Import if connected => self.ask_import(),
            ContactAction::New if connected => {
                let books: Vec<Book> = self.cards.data.writable().into_iter().cloned().collect();
                if books.is_empty() { return self.error_text("error_book_locked", ""); }
                self.cards.form = Some(ContactForm::new(None, books, &Typed::default()));
            }
            ContactAction::New | ContactAction::Import | ContactAction::Server => self.open_server_form(None),
            ContactAction::Edit => if let Some(c) = here { self.cards.form = Some(ContactForm::new(Some(c.id.clone()), vec![], &Typed::of(&c))); },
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
        let (id, book, typed) = (form.id.clone(), form.books.get(form.chosen).map(|b| b.url.clone()).unwrap_or_default(), form.typed());
        self.job(move |e| e.save_contact(id.as_ref(), &book, &typed), |app, r| if let Some(id) = app.form_done(r) {
            app.say("contact_saved");
            app.load_contacts();
            app.cards.show(id);
        });
    }

    fn form_done<T>(&mut self, r: mince_backend::Result<T>) -> Option<T> {
        self.cards.busy = false;
        let done = self.ok(r);
        if done.is_some() { self.cards.form = None; }
        done
    }
}
