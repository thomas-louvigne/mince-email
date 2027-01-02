//! The menus of the right button: on a folder, on a mail.

use crate::api::ask;
use crate::icons::icon;
use crate::popup::{AskFor, Command, Popup};
use crate::state::{Answer, Ctx, Focus};
use leptos::prelude::*;
use mince_core::folders::{own_name, renamed};
use mince_core::keybindings::Place;
use mince_core::line::menu;
use mince_core::list::{emptied_by, in_junk};
use mince_core::mail::{short, Folder, FolderKind};
use mince_core::rules::sorts;
use mince_core::tags::{color, COLORS};
use mince_core::wire::Source;
use serde_json::json;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, MouseEvent};

/// Where the menu opens: at the mouse; under what it is about when the keyboard asked for it.
fn place(ev: &MouseEvent) -> (f64, f64) {
    ev.prevent_default();
    let (x, y) = (f64::from(ev.client_x()), f64::from(ev.client_y()));
    if (x, y) != (0.0, 0.0) { return (x, y); }
    ev.current_target().and_then(|t| t.dyn_into::<HtmlElement>().ok()).map(|e| under(&e)).unwrap_or_default()
}

/// Blue is the colour of the links of the theme.
fn tag_style(color: &str) -> String { format!("--line: var(--{})", if color == "blue" { "link" } else { color }) }

fn under(e: &HtmlElement) -> (f64, f64) { let r = e.get_bounding_client_rect(); (r.left() + 24.0, r.bottom()) }

impl Ctx {
    /// What can be done to the folder `name`, or in the account when there is none.
    pub fn folder_menu(self, ev: &MouseEvent, account: &str, name: Option<&str>) { self.open_folder_menu(account, name, place(ev)); }

    /// The menu of the folder shown.
    pub fn menu_of_source(self) {
        let Source::Folder { account, name } = self.source.get_untracked() else { return };
        let here = document().query_selector(".entries [data-folder][aria-current=true]").ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok());
        if let Some(e) = here { self.open_folder_menu(&account, Some(&name), under(&e)); }
    }

    fn open_folder_menu(self, account: &str, name: Option<&str>, at: (f64, f64)) {
        let open = |p: Popup| Command::Open(Box::new(p));
        let asked = |inside: Option<String>| open(Popup::Ask(AskFor::Folder(account.to_string(), inside), String::new()));
        let mut lines = vec![("new_folder", self.t("menu_new"), asked(None))];
        self.folders.with_untracked(|all| {
            let Some(f) = all.iter().find(|f| f.account == account && Some(f.name.as_str()) == name) else { return };
            let source = Source::Folder { account: f.account.clone(), name: f.name.clone() };
            match f.kind {
                FolderKind::Junk => lines.push(("delete_mail", self.t("action_delete_all_spam"), Command::DeleteAllSpam(source))),
                FolderKind::Trash => lines.push(("delete_mail", self.t("action_empty_trash"), Command::EmptyTrash(source))),
                _ => {}
            }
            let mark = |read: bool| Command::MarkAll(f.account.clone(), f.name.clone(), read);
            if f.unread > 0 { lines.push(("mark_read", self.t("menu_all_read"), mark(true))); }
            lines.push(("mark_unread", self.t("menu_all_unread"), mark(false)));
            if sorts(f.kind) { lines.push(("sync", self.t("menu_apply_rules"), Command::ApplyRules(f.account.clone(), f.name.clone()))); }
            let Some(tag) = f.tag() else { return };
            let own = short(own_name(all, f)).to_string();
            lines.push(("tag_mail", self.with_values("menu_new_inside", &[("name", &own)]), asked(Some(tag.to_string()))));
            lines.push(("edit", self.t("menu_rename"), Command::Rename(f.clone())));
            let colors = std::iter::once(("close", None)).chain(COLORS.map(|c| (c, Some(c)))).map(|(sign, c)| (sign, self.t(&format!("tag_color_{}", c.unwrap_or("none"))), Command::Color(tag.to_string(), c)));
            lines.push(("more", self.t("menu_color"), open(Popup::Menu(colors.collect(), at))));
            let delete = Command::DeleteFolder(f.account.clone(), f.name.clone(), own.clone());
            lines.push(("delete_mail", self.t("menu_delete"), open(Popup::Confirm(self.with_values("folder_delete", &[("name", &own)]), delete))));
        });
        self.popup.set(Some(Popup::Menu(lines, at)));
    }

    pub fn rename_folder(self, f: Folder, new: String) {
        let said = self.with_values("folder_renamed", &[("name", new.trim())]);
        self.run(async move { let to = ask("rename_folder", json!({ "account": f.account, "name": f.name, "new": new })).await?; self.folder_is(f, to, said).await });
    }

    /// The tag `f` put in the folder `into`, or in none.
    pub fn move_folder(self, f: Folder, into: Option<String>) {
        let said = self.with_values("folder_moved", &[("name", &self.name_alone(&f))]);
        self.run(async move { let to = ask("move_folder", json!({ "account": f.account, "name": f.name, "into": into })).await?; self.folder_is(f, to, said).await });
    }

    /// The folder `f` has the name `to` now. Open, or the mail read in it, it stays so.
    async fn folder_is(self, f: Folder, to: String, said: String) -> Answer<()> {
        let follow = |account: &str, name: &mut String| if account == f.account && let Some(new) = renamed(name, &f.name, &to, f.sign) { *name = new; };
        self.source.update(|s| if let Source::Folder { account, name } = s { follow(account, name); });
        self.opened.update(|o| if let Some(o) = o { let id = &mut o.mail.envelope.id; follow(&id.account, &mut id.folder); });
        self.load_setup().await?;
        self.refresh().await?;
        self.say(said);
        Ok(())
    }

    /// The name of the folder without those it is in.
    pub fn name_alone(&self, f: &Folder) -> String { self.folders.with_untracked(|all| short(own_name(all, f)).to_string()) }

    /// The colour of a tag, for a style.
    pub fn tag_color(&self, tag: &str) -> Option<String> { self.setup.with(|s| color(&s.settings.tag_colors, tag)).map(tag_style) }

    /// What can be done to the mails of the line `row`: all those selected when it is one of them.
    pub fn mail_menu(self, ev: &MouseEvent, row: usize) {
        let at = place(ev);
        if self.source.with_untracked(|s| *s == Source::Drafts) { return; }
        let mails = self.held_by(row);
        if !self.picked.with_untracked(|p| mails.iter().any(|e| p.contains(&e.id))) { self.picked.update(|p| p.clear()); }
        self.row_at.set(row);
        self.focus.set(Focus::Mails);
        let junk = self.folders.with_untracked(|f| in_junk(f, &mails));
        let all = self.folders.with_untracked(|f| self.source.with_untracked(|s| emptied_by(f, s)));
        let lines = menu(junk, &mails).into_iter().chain(all).map(|a| (a.id(), self.t(&format!("action_{}", a.id())), Command::Run(Place::Mail, a.id())));
        self.popup.set(Some(Popup::Menu(lines.collect(), at)));
    }
}

/// The lines of a menu; the arrows go from one to the other.
#[component]
pub fn Menu(lines: Vec<(&'static str, String, Command)>, at: (f64, f64)) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let node = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move |_| if let Some(d) = node.get() { let _ = d.show_modal(); });
    let key = move |ev: web_sys::KeyboardEvent| {
        let n = match ev.key().as_str() { "ArrowDown" => 1, "ArrowUp" => -1, _ => return };
        ev.prevent_default();
        let Some(all) = node.get_untracked().map(|d| d.children()) else { return };
        let here = document().active_element();
        let place = (0..all.length()).find(|&i| all.item(i) == here).map_or(0, |i| i as i32 + n).rem_euclid(all.length().max(1) as i32);
        if let Some(b) = all.item(place as u32).and_then(|e| e.dyn_into::<HtmlElement>().ok()) { let _ = b.focus(); }
    };
    // A press beside the menu is on the dialog itself
    let beside = move |ev: MouseEvent| if ev.target() == ev.current_target() { ctx.close_popup(); };
    let height = lines.len() as f64 * 2.5 + 1.0;
    view! {
        <dialog class="menu" role="menu" node_ref=node style=format!("left: min({}px, 100vw - 19em); top: min({}px, 100vh - {height}em)", at.0, at.1)
            on:cancel=move |ev: web_sys::Event| { ev.prevent_default(); ctx.close_popup(); } on:mousedown=beside on:contextmenu=|ev| ev.prevent_default() on:keydown=key>
            {lines.into_iter().map(|(sign, label, command)| {
                let keys = if let Command::Run(_, id) = &command { ctx.shortcut(id) } else { String::new() };
                view! { <button role="menuitem" on:click=move |_| { ctx.close_popup(); ctx.command(command.clone()); }>{if COLORS.contains(&sign) { view! { <i class="dot" style=tag_style(sign)></i> }.into_any() } else { icon(sign).into_any() }}<span>{label}</span><kbd>{keys}</kbd></button> }
            }).collect_view()}
        </dialog>
    }
}
