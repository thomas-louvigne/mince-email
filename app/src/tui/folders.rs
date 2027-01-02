//! The folders of the user in the terminal: their menu, where a new one goes, their
//! other names. The menu of a mail too.

use super::input;
use super::popup::{Ask, Choice, Command, New, Popup};
use super::state::{App, Entry, Focus, Source};
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::folders::{parents, renamed};
use mince_core::line::menu;
use mince_core::list::{behind, in_junk};
use mince_core::mail::{Folder, MailId, FolderKind};
use mince_core::rules::sorts;
use mince_core::tags::{paint, COLORS};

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

    /// The line of the folder whose name is being changed.
    pub fn renamed_at(&self) -> Option<usize> {
        let (r, _) = self.renaming.as_ref()?;
        self.entries.iter().position(|e| matches!(e, Entry::Folder(f) if f.account == r.account && f.name == r.name))
    }

    /// A key while a name is being changed: Enter keeps it, Escape leaves it as it was.
    pub fn renaming_key(&mut self, key: &KeyEvent) {
        let Some((f, mut input)) = self.renaming.take() else { return };
        match key.code {
            KeyCode::Enter => self.rename_folder(f, input.value()),
            KeyCode::Esc => {}
            _ => { input::press(&mut input, key); self.renaming = Some((f, input)); }
        }
    }

    pub fn rename_folder(&mut self, f: Folder, new: &str) {
        let (new, shown) = (new.to_string(), new.trim().to_string());
        self.job({ let f = f.clone(); move |e| e.rename_folder(&f.account, &f.name, &new) }, move |app, r| {
            if let Some(to) = app.ok(r) { app.folder_is(&f, &to); app.say_with("folder_renamed", &[("name", &shown)]); }
        });
    }

    /// The tag `f` put in the folder `into`, or in none.
    pub fn move_folder(&mut self, f: Folder, into: Option<String>) {
        let shown = self.name_alone(&f);
        self.job({ let f = f.clone(); move |e| e.move_folder(&f.account, &f.name, into.as_deref()) }, move |app, r| {
            if let Some(to) = app.ok(r) { app.folder_is(&f, &to); app.say_with("folder_moved", &[("name", &shown)]); }
        });
    }

    /// The folder `f` has the name `to` now. Open, or the mail read in it, it stays so.
    fn folder_is(&mut self, f: &Folder, to: &str) {
        let follow = |account: &str, name: &mut String| if account == f.account && let Some(new) = renamed(name, &f.name, to, f.sign) { *name = new; };
        if let Source::Folder { account, name } = &mut self.source { follow(account, name); }
        if let Some(r) = &mut self.reading { let id = &mut r.mail.envelope.id; follow(&id.account, &mut id.folder); }
        self.refresh();
    }

    pub fn color_tag(&mut self, tag: String, color: Option<&str>) {
        let mut s = self.settings.clone();
        paint(&mut s.tag_colors, &tag, color, &self.folders().cloned().collect::<Vec<_>>());
        let kept = self.engine.set_settings(s);
        self.ok(kept);
        self.settings = self.engine.settings();
    }

    /// What can be done to the folder, or in the account, of the line `at`.
    pub fn folder_menu(&mut self, at: usize) {
        let (account, folder) = match self.entries.get(at) { Some(Entry::Folder(f)) => (f.account.clone(), Some(f.clone())), Some(Entry::Account(name)) => (name.clone(), None), _ => return };
        let mut items = vec![(self.t("menu_new"), Command::Ask(Ask::Folder(account.clone(), None), String::new()))];
        let title = folder.as_ref().map_or(account.clone(), |f| self.folder_title(f));
        if let Some(f) = &folder {
            let source = Source::Folder { account: f.account.clone(), name: f.name.clone() };
            match f.kind {
                FolderKind::Junk => items.push((self.t("action_delete_all_spam"), Command::DeleteAllSpam(source))),
                FolderKind::Trash => items.push((self.t("action_empty_trash"), Command::EmptyTrash(source))),
                _ => {}
            }
            let mark = |key: &str, read: bool| (self.t(key), Command::MarkAll(f.account.clone(), f.name.clone(), read));
            if f.unread > 0 { items.push(mark("menu_all_read", true)); }
            items.push(mark("menu_all_unread", false));
            if sorts(f.kind) { items.push((self.t("menu_apply_rules"), Command::ApplyRules(f.account.clone(), f.name.clone()))); }
        }
        if let Some(f) = folder && let Some(tag) = f.tag().map(String::from) {
            let own = self.name_alone(&f);
            let colors = std::iter::once(None).chain(COLORS.map(Some)).map(|c| (self.t(&format!("tag_color_{}", c.unwrap_or("none"))), Command::Color(tag.clone(), c))).collect();
            items.push((self.texts.with("menu_new_inside", &[("name", &own)]), Command::Ask(Ask::Folder(account.clone(), Some(tag)), String::new())));
            items.push((self.t("menu_rename"), Command::Rename(f.clone())));
            items.push((self.t("menu_color"), Command::Colors(own.clone(), colors)));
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
        let all = self.emptied_by();
        let items = menu(in_junk(&folders, &mails), &mails).into_iter().chain(all).map(|a| (self.with_shortcut(a.id()), Command::Mail(a))).collect();
        let title = match mails.as_slice() { [one] => one.subject.clone(), m => self.texts.with("mails_count", &[("count", &m.len().to_string())]) };
        self.popup = Some(Popup::Choose(Choice::new(&title, items)));
    }
}
