//! The contacts of a CSV file: its path typed, then where they go.

use crate::tui::popup::{Ask, Choice, Command, Popup};
use crate::tui::state::App;
use mince_core::contact::{ImportFile, Imported};
use std::path::PathBuf;

impl App {
    pub(super) fn ask_import(&mut self) {
        if self.cards.data.writable().is_empty() { return self.error_text("error_book_locked", ""); }
        self.popup = Some(Popup::ask(self.t("import_prompt"), Ask::Import, ""));
    }

    /// The file read, then the books it can go to, beside their contacts or in their place.
    pub fn read_import(&mut self, path: &str) {
        let Some(path) = mince_backend::config::typed(path) else { return };
        self.job(move |e| e.read_import(&path), |app, r| if let Some(file) = app.ok(r) { app.choose_import(&file); });
    }

    fn choose_import(&mut self, file: &ImportFile) {
        let path = PathBuf::from(&file.path);
        let count = file.count.to_string();
        let mut items = vec![];
        for (book, there) in self.cards.data.to_import() {
            let there = there.to_string();
            let values = [("name", book.name.as_str()), ("count", count.as_str()), ("there", there.as_str())];
            items.push((self.texts.with("import_add_to", &values), Command::Import(path.clone(), book.url.clone(), false)));
            if there != "0" {
                items.push((self.texts.with("import_replace_in", &values), Command::Confirm(self.texts.with("import_sure", &values), Box::new(Command::Import(path.clone(), book.url.clone(), true)))));
            }
        }
        self.popup = Some(Popup::Choose(Choice::new(&self.texts.with("import_found", &[("count", &count)]), items)));
        if file.without > 0 { self.say_with("import_without", &[("count", &file.without.to_string())]); }
    }

    pub fn import(&mut self, path: PathBuf, book: String, replace: bool) {
        if std::mem::replace(&mut self.cards.importing, true) { return; }
        self.say("import_starts");
        self.job(move |e| e.import_contacts(&path, &book, replace), |app, r| {
            app.cards.importing = false;
            let Some(Imported { added, removed, backup }) = app.ok(r) else { return };
            app.load_contacts();
            app.say_with(if backup.is_empty() { "import_done" } else { "import_replaced" }, &[("count", &added.to_string()), ("there", &removed.to_string()), ("path", &backup)]);
        });
    }
}
