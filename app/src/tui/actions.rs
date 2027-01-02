//! The keys and the mouse, taken to the actions of the shortcuts.

use super::popup::{Ask, Command, Popup};
use super::state::{App, Focus, Source};
use super::{keys, view};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use mince_core::wire::Action;
use mince_core::keybindings::{AppAction, ComposeAction, EditorAction, MailAction, Place, Resolution, ViAction};
use mince_core::list::key_of;
use ratatui::layout::Position;

impl App {
    pub fn key(&mut self, key: KeyEvent) {
        // Mails held by the mouse are let go
        if self.held.take().is_some_and(|h| h.moved) { self.status = Default::default(); return; }
        if self.popup.is_some() { return self.popup_key(&key); }
        if self.renaming.is_some() { return self.renaming_key(&key); }
        if self.finding.is_some() { return self.finding_key(&key); }
        let writing = self.focus == Focus::Compose && self.compose.is_some();
        if writing && self.editor_waits(&key) { return self.after_edit(); }
        let places = Place::TOGETHER[if !writing { 0 } else if self.compose.as_ref().is_some_and(|c| c.commands()) { 2 } else { 1 }];
        let Some(token) = keys::token(&key) else { return };
        match self.chord.step(&self.kb, places, &token) {
            Resolution::Action(place, id) => { self.quiet(place == Place::Mail && MailAction::from_id(&id).is_some_and(MailAction::only_moves)); self.run(place, &id, &key); }
            Resolution::Pending(keys) => self.status = (format!("{keys} …"), false),
            Resolution::Aborted => self.status = Default::default(),
            Resolution::None if writing => { self.compose_key(&key); self.after_edit(); }
            Resolution::None => self.plain_key(&key),
        }
    }

    fn run(&mut self, place: Place, id: &str, key: &KeyEvent) {
        match place {
            Place::App => if let Some(a) = AppAction::from_id(id) { self.app_action(a) },
            Place::Mail => match MailAction::from_id(id) {
                // The arrows go through the mail read, the other keys to the one beside
                Some(MailAction::Next) if key.code == KeyCode::Down => self.step(1),
                Some(MailAction::Previous) if key.code == KeyCode::Up => self.step(-1),
                Some(a) => self.mail_action(a),
                None => {}
            },
            // They have their own keys, in their tab
            Place::Contacts => {}
            Place::Compose => if let Some(a) = ComposeAction::from_id(id) { self.compose_action(a) },
            Place::Editor => if let Some(a) = EditorAction::from_id(id) { self.edit(a, key) },
            Place::Vi => if let (Some(a), Some(c)) = (ViAction::from_id(id), &mut self.compose) { c.editor.vi_command(a); self.after_edit(); },
        }
    }

    /// The keys that work whatever the shortcuts, on the frames.
    fn plain_key(&mut self, key: &KeyEvent) {
        match key.code {
            KeyCode::Down => self.step(1),
            KeyCode::Up => self.step(-1),
            KeyCode::Enter => self.mail_action(MailAction::Open),
            KeyCode::Tab | KeyCode::Right => self.region(true),
            KeyCode::BackTab | KeyCode::Left => self.region(false),
            KeyCode::Esc if self.focus == Focus::Mails && !self.picked.is_empty() => self.picked.clear(),
            KeyCode::Esc if self.focus == Focus::Reader => if self.settings.beside && self.tabs.at() == 0 { self.focus = Focus::Mails; } else { self.close(); },
            KeyCode::Esc if self.tabs.at() == 0 => self.leave_search(),
            _ => {}
        }
    }

    /// Whether the action `id` waits for a first account.
    pub fn lacks_account(&self, id: &str) -> bool { AppAction::from_id(id).is_some_and(AppAction::needs_account) && self.engine.accounts().is_empty() }

    pub fn app_action(&mut self, action: AppAction) {
        if action == AppAction::Sync && self.in_contacts() { return self.sync_contacts(); }
        if self.lacks_account(action.id()) { return self.error_text("error_no_account", ""); }
        // What they show is in the mailbox
        if self.in_contacts() && action == AppAction::NextAccount { self.go_tab(0); }
        match action {
            AppAction::Compose => self.new_mail(),
            AppAction::Search => self.start_search(),
            AppAction::CommandList => self.list_commands(),
            AppAction::ShowShortcuts => self.list_shortcuts(),
            AppAction::Sync => self.job(|e| e.sync_all(), |_, ()| ()),
            AppAction::NextAccount => self.next_account(),
            AppAction::NextRegion => if !self.next_field(true) { self.region(true) },
            AppAction::PreviousRegion => if !self.next_field(false) { self.region(false) },
            AppAction::NextTab => self.go_tab(self.tabs.beside(true)),
            AppAction::PreviousTab => self.go_tab(self.tabs.beside(false)),
            AppAction::ToggleBeside => { let s = &self.settings; self.keep_settings(mince_core::Settings { beside: !s.beside, ..s.clone() }); }
            AppAction::OpenContacts => self.open_contacts(),
            AppAction::OpenSettings => self.open_settings(),
            AppAction::NewVersion => self.look_for_version(),
            AppAction::Close => self.close(),
            AppAction::Quit => self.quit = self.put_away(),
        }
    }

    pub fn compose_action(&mut self, action: ComposeAction) {
        if self.compose.is_none() || (self.editing_file() && action != ComposeAction::SaveDraft) { return; }
        match action {
            ComposeAction::Send => self.send(),
            ComposeAction::SaveDraft => { self.save_draft(); }
            ComposeAction::Attach => self.popup = Some(Popup::ask(self.t("attach_prompt"), Ask::Attach, "")),
            ComposeAction::ToggleHtml => self.toggle_html(),
            ComposeAction::ToggleFormat => self.toggle_format(),
            ComposeAction::InsertImage => self.popup = Some(Popup::ask(self.t("image_prompt"), Ask::Image, "")),
            ComposeAction::ShowCopies => self.show_copies(),
            ComposeAction::ChooseSignature => self.choose_signature(),
            ComposeAction::NextSender => self.next_sender(),
        }
    }

    pub fn mail_action(&mut self, action: MailAction) {
        match action {
            MailAction::Next => self.beside(1),
            MailAction::Previous => self.beside(-1),
            MailAction::First => self.step(isize::MIN),
            MailAction::Last => self.step(isize::MAX),
            MailAction::ScrollDown => self.page(1),
            MailAction::ScrollUp => self.page(-1),
            MailAction::Open => self.open_here(),
            MailAction::OpenInTab => if let Some(id) = self.current().map(|e| e.id.clone()) { self.open_in_tab(&id); },
            MailAction::ToggleThread => self.toggle_thread(),
            MailAction::Delete if self.source == Source::Drafts && self.focus == Focus::Mails => {
                let Some(d) = self.drafts.get(self.row_at) else { return };
                self.popup = Some(Popup::Confirm { text: self.t("draft_delete"), then: Command::DeleteDraft(d.file.clone()) });
            }
            MailAction::Delete => self.delete(),
            MailAction::Reply => self.reply(false),
            MailAction::ReplyAll => self.reply(true),
            MailAction::Forward => self.forward(),
            MailAction::Archive => self.do_to_targets(|_| Action::Archive),
            MailAction::ToggleRead => self.do_to_targets(|m| Action::Seen(m.iter().any(|e| !e.flags.seen))),
            MailAction::MarkRead => self.do_to_targets(|_| Action::Seen(true)),
            MailAction::MarkUnread => self.do_to_targets(|_| Action::Seen(false)),
            MailAction::ToggleStar => self.do_to_targets(|m| Action::Star(!m.iter().any(|e| e.flags.starred))),
            MailAction::Move => self.choose_folder(),
            MailAction::Tag => self.choose_tag(),
            MailAction::NewFolder => { let account = self.account(); self.command(Command::Ask(Ask::Folder(account, None), String::new())); }
            MailAction::FolderMenu => self.folder_menu(self.entry_at),
            MailAction::Spam => self.do_to_targets(|_| Action::Spam),
            MailAction::NotSpam => self.not_spam(),
            MailAction::DeleteAllSpam => self.delete_all_spam(&self.source.clone()),
            MailAction::EmptyTrash => self.empty_trash(&self.source.clone()),
            MailAction::Select => self.pick(),
            MailAction::SelectAll => self.pick_all(),
            MailAction::Undo => self.undo(),
            MailAction::SaveAsFile => self.keep(),
            MailAction::SaveAttachments => self.save_attachments(),
            MailAction::ShowInFolder => self.show_in_folder(),
            // The terminal shows the text of the mail: it has no images
            MailAction::LoadImages => {}
            // But the window shares its settings
            MailAction::AlwaysLoadImages => self.always_show_images(),
            MailAction::Find => self.app_action(AppAction::Search),
        }
    }

    /// The mail of the next line of the list (`n` is 1) or of the one before (-1), read when one is.
    fn beside(&mut self, n: isize) {
        if self.focus != Focus::Reader { return self.step(n); }
        let to = self.row_at.saturating_add_signed(n);
        if self.source == Source::Drafts || to == self.row_at || to >= self.lines() { return; }
        self.row_at = to;
        if let Some(id) = self.selected().map(|e| e.id.clone()) { self.read(&id); }
    }

    /// The cursor of the frame with the keyboard moved by `n`.
    fn step(&mut self, n: isize) {
        let moved = |at: usize, len: usize| (at as isize).saturating_add(n).clamp(0, len.saturating_sub(1) as isize) as usize;
        match self.focus {
            Focus::Folders => {
                let to = moved(self.entry_at, self.entries.len());
                // Over the names of the accounts, which are not folders
                let title = |i: usize| matches!(self.entries.get(i), Some(super::state::Entry::Account(_)));
                let step: isize = if n < 0 { -1 } else { 1 };
                let free = std::iter::successors(Some(to), |i| i.checked_add_signed(step).filter(|i| *i < self.entries.len())).find(|i| !title(*i));
                if let Some(to) = free { self.entry_at = to; }
            }
            Focus::Mails | Focus::Compose => self.row_at = moved(self.row_at, self.lines()),
            Focus::Reader => self.scroll(n),
            Focus::Thread => if let Some(r) = &mut self.reading { r.thread_at = moved(r.thread_at, r.thread.len()); },
            Focus::Attachments => if let Some(r) = &mut self.reading { r.attachment_at = moved(r.attachment_at, r.mail.attachments.len()); },
        }
    }

    /// A page further in the list when it has the keyboard, else in the mail.
    fn page(&mut self, n: isize) {
        if self.focus != Focus::Mails { return self.scroll(n * 10); }
        let height = self.areas.iter().find(|(_, f)| *f == Focus::Mails).map_or(20, |(a, _)| a.height as isize);
        self.step(n * (height / 2 - 1).max(1));
    }

    fn scroll(&mut self, n: isize) {
        if let Some(r) = &mut self.reading { r.scroll = (r.scroll as isize).saturating_add(n).clamp(0, u16::MAX as isize) as u16; }
    }

    /// What the cursor is on, opened.
    pub fn open_here(&mut self) {
        match self.focus {
            Focus::Folders => if self.open_entry(self.entry_at) { self.focus = Focus::Mails },
            Focus::Mails if self.source == Source::Drafts => if let Some(d) = self.drafts.get(self.row_at).cloned() { self.compose(d.draft, Some(d.file)); },
            Focus::Mails | Focus::Thread => if let Some(id) = self.current().map(|e| e.id.clone()) {
                // It takes the place of the mail being written, which waits in the drafts
                if self.writing_here() { if !self.save_draft() { return; } self.compose = None; }
                self.read(&id);
            },
            Focus::Attachments => self.save_attachments(),
            Focus::Reader | Focus::Compose => {}
        }
    }

    fn toggle_thread(&mut self) {
        let Some(key) = key_of(&self.mails, self.row_at, &self.rows).filter(|_| self.settings.conversations) else { return };
        // Folded, the cursor goes to the line of the conversation
        if self.unfolded.remove(&key) { while self.rows.get(self.row_at).is_some_and(|r| r.count == 0) { self.row_at -= 1; } } else { self.unfolded.insert(key); }
        self.fold();
    }

    fn next_account(&mut self) {
        use super::state::Entry;
        let inboxes: Vec<usize> = (0..self.entries.len()).filter(|&i| self.entries[i] == Entry::Inboxes || matches!(&self.entries[i], Entry::Folder(f) if f.kind == mince_core::mail::FolderKind::Inbox)).collect();
        let Some(&to) = inboxes.iter().find(|&&i| i > self.entry_at).or(inboxes.first()) else { return };
        self.open_entry(to);
    }

    /// The mail written closed, else the tab, the mail read, else the results of a search.
    fn close(&mut self) {
        if self.compose.is_some() && self.focus == Focus::Compose { self.close_compose(); }
        else if self.tabs.at() > 0 { self.close_tab(); }
        else if self.reading.take().is_some() { self.focus = Focus::Mails; }
        else if matches!(self.source, Source::Search(_)) { self.leave_search(); }
    }

    /// The parts of the screen that can have the keyboard, in order.
    fn regions(&self) -> Vec<Focus> {
        let shown = |f| self.areas.iter().any(|(_, g)| *g == f);
        [Focus::Folders, Focus::Mails, Focus::Compose, Focus::Reader, Focus::Thread, Focus::Attachments].into_iter().filter(|f| *f == self.focus || shown(*f)).collect()
    }

    fn region(&mut self, forward: bool) {
        let regions = self.regions();
        let at = regions.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = regions[(at + if forward { 1 } else { regions.len() - 1 }) % regions.len()];
    }

    pub fn mouse(&mut self, m: MouseEvent) {
        let here = Position::new(m.column, m.row);
        let pressed = m.kind == MouseEventKind::Down(MouseButton::Left);
        if matches!(m.kind, MouseEventKind::Down(_)) { self.renaming = None; self.finding = None; }
        if pressed && self.tab_bar.contains(here) && (self.popup.is_none() || self.in_settings() || self.in_contacts()) {
            if let Some(to) = self.tab_at((m.column - self.tab_bar.x) as usize) && to != self.tabs.at() { self.go_tab(to); }
            return;
        }
        if self.popup.is_some() { self.held = None; return; }
        match m.kind {
            MouseEventKind::Drag(MouseButton::Left) => return self.drag_to(here),
            MouseEventKind::Up(MouseButton::Left) => return self.let_go(),
            _ => {}
        }
        if pressed && self.search_bar.contains(here) { return self.start_search(); }
        let Some((area, focus)) = self.areas.iter().copied().find(|(a, _)| a.contains(here)) else { return };
        match m.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let n = if m.kind == MouseEventKind::ScrollDown { 3 } else { -3 };
                match (focus, &mut self.compose) {
                    (Focus::Compose, Some(c)) => {
                        // Among images, the cursor stays on the first line: the others may be out of view
                        let height = if c.pictures.any() { 1 } else { c.height };
                        c.editor.scroll(n, height);
                    }
                    _ => { let was = std::mem::replace(&mut self.focus, focus); self.step(n); self.focus = was; }
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                let row = (m.row - area.y) as usize;
                match focus { Focus::Folders => self.folder_menu(row + self.folder_list.offset()), Focus::Mails => self.mail_menu(row / 2 + self.mail_list.offset()), _ => {} }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.focus = focus;
                let column = (m.column - area.x) as usize;
                let row = (m.row - area.y) as usize;
                if focus == Focus::Mails && m.modifiers.contains(KeyModifiers::CONTROL) && self.source != Source::Drafts {
                    self.row_at = (row / 2 + self.mail_list.offset()).min(self.lines().saturating_sub(1));
                    return self.mail_action(MailAction::OpenInTab);
                }
                self.click(focus, column, row, here);
            }
            _ => {}
        }
    }

    /// A click at `column`, `row` of the inside of a part.
    fn click(&mut self, focus: Focus, column: usize, row: usize, here: Position) {
        match focus {
            Focus::Folders => {
                let at = row + self.folder_list.offset();
                // A tag is opened once the button is up: it may be dragged
                if at < self.entries.len() && !self.grab_tag(at, here) && self.open_entry(at) { self.focus = Focus::Mails; }
            }
            Focus::Mails => {
                let at = row / 2 + self.mail_list.offset();
                if row.is_multiple_of(2) && column == super::view::fold_at(self) && self.rows.get(at).is_some_and(|r| r.count > 1) && self.source != Source::Drafts {
                    self.row_at = at;
                    return self.toggle_thread();
                }
                // Opened once the button is up: it may be dragged
                if at < self.lines() { self.row_at = at; self.grab(here); }
            }
            Focus::Thread => if let Some(r) = &mut self.reading && row < r.thread.len() { r.thread_at = row; self.open_here(); },
            Focus::Attachments => if let Some(r) = &mut self.reading && row < r.mail.attachments.len() { r.attachment_at = row; },
            Focus::Compose => if let Some(c) = &mut self.compose {
                let (head, rows) = (view::compose_head(c), c.rows());
                if let Some(field) = rows.get(row) { c.field = Some(*field); }
                else if row < head && row == rows.len() {
                    // The buttons, a space after each
                    let mut left = column;
                    let hit = c.bar(&self.texts).into_iter().find(|(name, ..)| { let wide = name.chars().count(); let hit = left < wide; left = left.saturating_sub(wide + 1); hit });
                    c.field = None;
                    if let Some((_, place, id)) = hit { self.run(place, id, &KeyCode::Null.into()); }
                }
                else if row >= head {
                    c.field = None;
                    let gutter = c.editor.gutter();
                    c.editor.click(c.pictures.line_at(c.editor.top, row - head), (column + c.editor.left).saturating_sub(gutter));
                }
            },
            Focus::Reader => {}
        }
    }
}
