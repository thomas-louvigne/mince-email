//! The folders of the user in the terminal: their menu, where a new one goes, their
//! other names. The menu of a mail too.

use super::popup::{Ask, Choice, Command, New, Popup};
use super::state::{App, Entry, Focus, Source};
use mince_core::folders::{own_name, parents};
use mince_core::keybindings::MailAction;
use mince_core::list::{behind, in_junk};
use mince_core::mail::{short, Folder, MailId};

impl App {
    /// Where the new folder goes, asked when it can be in another.
    pub fn place_folder(&mut self, new: New, name: &str) {
        let name = name.trim();
        if name.is_empty() { return; }
        let folders: Vec<Folder> = self.folders().cloned().collect();
        let parents = parents(&folders, &new.accounts());
        if name.contains('/') || parents.is_empty() { return self.command(new.made(name.into())); }
        let alone = self.t("folder_alone");
        let items = std::iter::once((alone.clone(), new.made(name.into()))).chain(parents.into_iter().map(|p| (self.texts.with("folder_inside", &[("name", &p)]), new.made(format!("{p}/{name}"))))).collect();
        self.popup = Some(Popup::Choose(Choice { alone: Some(alone), ..Choice::new(&self.texts.with("folder_where", &[("name", name)]), items) }));
    }

    /// The name typed for a new folder, in the tag `inside` or where it is said next.
    pub fn name_folder(&mut self, account: String, inside: Option<String>, name: &str) {
        match inside {
            Some(tag) if !name.trim().is_empty() => self.command(Command::CreateFolder(account, format!("{tag}/{}", name.trim()))),
            _ => self.place_folder(New::Folder(account), name),
        }
    }

    pub fn rename_folder(&mut self, f: Folder, new: &str) {
        let (new, shown) = (new.to_string(), new.trim().to_string());
        self.job({ let f = f.clone(); move |e| e.rename_folder(&f.account, &f.name, &new) }, move |app, r| {
            let Some(to) = app.ok(r) else { return };
            // Open, it stays so
            if app.source == (Source::Folder { account: f.account.clone(), name: f.name }) { app.source = Source::Folder { account: f.account, name: to }; }
            app.refresh();
            app.say_with("folder_renamed", &[("name", &shown)]);
        });
    }

    /// What can be done to the folder, or in the account, of the line `at`.
    pub fn folder_menu(&mut self, at: usize) {
        let (account, folder) = match self.entries.get(at) { Some(Entry::Folder(f)) => (f.account.clone(), Some(f.clone())), Some(Entry::Account(name)) => (name.clone(), None), _ => return };
        let mut items = vec![(self.t("menu_new"), Command::Ask(Ask::Folder(account.clone(), None), String::new()))];
        let title = folder.as_ref().map_or(account.clone(), |f| f.label.clone());
        if let Some(f) = folder && let Some(tag) = f.tag().map(String::from) {
            let all: Vec<Folder> = self.folders().cloned().collect();
            let own = short(own_name(&all, &f)).to_string();
            items.push((self.texts.with("menu_new_inside", &[("name", &own)]), Command::Ask(Ask::Folder(account.clone(), Some(tag)), String::new())));
            items.push((self.t("menu_rename"), Command::Ask(Ask::Rename(f.clone()), own.clone())));
            items.push((self.t("menu_delete"), Command::Confirm(self.texts.with("folder_delete", &[("name", &own)]), Box::new(Command::DeleteFolder(account, f.name, own)))));
        }
        self.popup = Some(Popup::Choose(Choice::new(&title, items)));
    }

    /// What can be done to the mails of the line `at`: all those selected when it is one of them.
    pub fn mail_menu(&mut self, at: usize) {
        if at >= self.lines() || self.source == Source::Drafts { return; }
        (self.row_at, self.focus) = (at, Focus::Mails);
        let line: Vec<MailId> = behind(&self.mails, &self.rows, at..=at).into_iter().map(|i| self.mails[i].id.clone()).collect();
        if !line.iter().any(|i| self.picked.contains(i)) { self.picked.clear(); }
        let (folders, mails): (Vec<Folder>, _) = (self.folders().cloned().collect(), self.targets());
        let spam = if in_junk(&folders, &mails) { MailAction::NotSpam } else { MailAction::Spam };
        let items = [MailAction::Reply, MailAction::Tag, spam, MailAction::Delete].map(|a| (self.with_shortcut(a.id()), Command::Mail(a))).to_vec();
        let title = match mails.as_slice() { [one] => one.subject.clone(), m => self.texts.with("mails_count", &[("count", &m.len().to_string())]) };
        self.popup = Some(Popup::Choose(Choice::new(&title, items)));
    }
}
