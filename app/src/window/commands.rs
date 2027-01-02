//! What the window asks: each command is a call of the engine.

use super::texts;
use crate::writing;
use mince_backend::{Engine, Error};
use mince_core::account::{Account, Service};
use mince_core::compose::Draft;
use mince_core::contact::{CardServer, ContactId, Contacts, ImportFile, Imported, Typed};
use mince_core::keybindings::Keybindings;
use mince_core::mail::{Envelope, Folder, MailId};
use mince_core::update::Update;
use mince_core::wire::{Action, ConfigFile, Failure, Opened, Saved, Setup, Source, Suggestion, Undone};
use mince_core::Settings;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{command, ipc::Invoke, AppHandle, Runtime, State};
use tauri_plugin_dialog::DialogExt;

type Answer<T> = Result<T, Failure>;
type E<'a> = State<'a, Arc<Engine>>;

pub fn handler<R: Runtime>() -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![setup, folders, mails, drafts, read, act, mark_read, mark_all, apply_rules, undo, keep, choose_folder, save_attachments, preview_attachment, preview_file, show_in_folder, always_show_images, new_draft, reply, forward, save_draft, delete_draft,
        send, attach, set_settings, set_keybindings, set_theme, suggest_account, save_account, test_account, test_contacts, remove_account, save_signature, delete_signature, sync, create_folder, rename_folder, move_folder, delete_folder, find_contacts, contacts, connect_contacts, sync_contacts, new_version, save_contact, delete_contact, choose_import, import_contacts, open_link, edit_file, save_file, reload, quit]
}

/// The themes built in.
const THEMES: [(&str, &str); 7] = [
    ("metro", include_str!("../../themes/metro.css")),
    ("day", include_str!("../../themes/day.css")), ("night", include_str!("../../themes/night.css")), ("paper", include_str!("../../themes/paper.css")),
    ("fjord", include_str!("../../themes/fjord.css")), ("dracula", include_str!("../../themes/dracula.css")), ("contrast", include_str!("../../themes/contrast.css")),
];

#[command(async)]
pub fn setup(engine: E) -> Setup {
    let settings = engine.settings();
    let built_in = |name: &str| THEMES.iter().find(|(n, _)| *n == name).map(|(_, css)| css.to_string());
    Setup {
        theme: built_in(&settings.theme).or_else(|| engine.files.theme(&settings.theme)).unwrap_or_else(|| THEMES[0].1.into()),
        texts: texts(&engine), keybindings: engine.files.keybindings(&settings.keybindings), signatures: engine.signatures(), phrases: engine.phrases(), accounts: engine.accounts(), own: engine.own(),
        wrong: engine.files.settings().1, settings,
    }
}

#[command(async)]
pub fn folders(engine: E) -> Answer<Vec<Folder>> { Ok(engine.folders()?) }

#[command(async)]
pub fn mails(engine: E, source: Source) -> Answer<Vec<Envelope>> {
    Ok(engine.mails(&source)?)
}

#[command(async)]
pub fn drafts(engine: E) -> Vec<Saved> { engine.drafts() }

#[command(async)]
pub fn read(engine: E, id: MailId, images: bool) -> Answer<Opened> { Ok(engine.read(&id, images)?) }

#[command(async)]
pub fn act(engine: E, ids: Vec<MailId>, action: Action) -> Answer<bool> { Ok(engine.act(&ids, &action)?) }

#[command(async)]
pub fn mark_read(engine: E, id: MailId) -> Answer<()> { Ok(engine.mark_read(&id)?) }

#[command(async)]
pub fn create_folder(engine: E, account: String, name: String) -> Answer<()> { Ok(engine.create_folder(&account, &name)?) }

#[command(async)]
pub fn rename_folder(engine: E, account: String, name: String, new: String) -> Answer<String> { Ok(engine.rename_folder(&account, &name, &new)?) }

#[command(async)]
pub fn move_folder(engine: E, account: String, name: String, into: Option<String>) -> Answer<String> { Ok(engine.move_folder(&account, &name, into.as_deref())?) }

#[command(async)]
pub fn delete_folder(engine: E, account: String, name: String) -> Answer<()> { Ok(engine.delete_folder(&account, &name)?) }

#[command(async)]
pub fn find_contacts(engine: E, account: Option<String>) -> Answer<Option<usize>> { Ok(engine.find_contacts(account.as_deref())?) }

/// The last action undone.
#[command(async)]
pub fn undo(engine: E) -> Answer<Option<Undone>> { Ok(engine.undo()?) }

#[command(async)]
pub fn keep(engine: E, id: MailId) -> Answer<String> { Ok(engine.keep(&id, engine.settings().recent_format)?.display().to_string()) }

/// The folder the user chooses to save in, from the last one; none when they give up.
#[command(async)]
pub fn choose_folder<R: Runtime>(app: AppHandle<R>, engine: E) -> Option<String> {
    let title = texts(&engine).get("save_where").to_string();
    let chosen = app.dialog().file().set_title(title).set_directory(engine.downloads()).blocking_pick_folder()?;
    Some(chosen.into_path().ok()?.display().to_string())
}

/// The attachments saved in `dir`: one, or all. Where each one is.
#[command(async)]
pub fn save_attachments(engine: E, id: MailId, index: Option<usize>, dir: PathBuf) -> Answer<Vec<String>> {
    Ok(engine.download(&id, index, &dir)?.iter().map(|p| p.display().to_string()).collect())
}

/// An attachment drawn, as an address for an image.
#[command(async)]
pub fn preview_attachment(engine: E, id: MailId, index: usize) -> Answer<String> { Ok(mince_backend::preview::address(&engine.preview(&id, index)?)?) }

/// An image of the user's in the mail being written: its address, its width and height.
#[command(async)]
pub fn preview_file(path: PathBuf) -> Answer<(String, u32, u32)> {
    let p = mince_backend::preview::file(&path, 800)?;
    Ok((mince_backend::preview::address(&p)?, p.width(), p.height()))
}

/// The sender whose remote images are shown from now on.
#[command(async)]
pub fn always_show_images(engine: E, id: MailId) -> Answer<String> { Ok(engine.always_show_images(&id)?) }

/// Every mail of the folder marked read, or not: how many changed, and whether it can be undone.
#[command(async)]
pub fn mark_all(engine: E, account: String, name: String, read: bool) -> Answer<(usize, bool)> { Ok(engine.mark_all(&account, &name, read)?) }

/// The rules followed by every mail of the folder: how many did, and whether it can be undone.
#[command(async)]
pub fn apply_rules(engine: E, account: String, name: String) -> Answer<(usize, bool)> { Ok(engine.apply_rules(&account, &name)?) }

#[command(async)]
pub fn show_in_folder(path: PathBuf) -> Answer<()> { Ok(crate::reveal::show(&path)?) }

#[command(async)]
pub fn new_draft(engine: E, account: String) -> Answer<Draft> { Ok(engine.new_draft(&account)?) }

#[command(async)]
pub fn reply(engine: E, id: MailId, all: bool) -> Answer<Draft> { Ok(writing::reply(&engine, &texts(&engine), &id, all)?) }

#[command(async)]
pub fn forward(engine: E, id: MailId) -> Answer<Draft> { Ok(writing::forward(&engine, &texts(&engine), &id)?) }

#[command(async)]
pub fn save_draft(engine: E, file: Option<String>, draft: Draft) -> Answer<String> { Ok(engine.save_draft(file.as_deref(), &draft)?) }

#[command(async)]
pub fn delete_draft(engine: E, file: String) -> Answer<()> { Ok(engine.delete_draft(&file)?) }

/// False when it was taken back. It may wait long: on a thread of its own.
#[command]
pub async fn send(engine: E<'_>, file: Option<String>, draft: Draft) -> Answer<bool> {
    let engine = engine.inner().clone();
    let sent = tauri::async_runtime::spawn_blocking(move || engine.send(file.as_deref(), &draft)).await;
    Ok(sent.map_err(|e| Error::Storage(e.to_string()))??)
}

/// The files the user chooses to attach.
#[command(async)]
pub fn attach<R: Runtime>(app: AppHandle<R>) -> Vec<String> {
    app.dialog().file().blocking_pick_files().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).map(|p| p.display().to_string()).collect()
}

#[command(async)]
pub fn set_settings(engine: E, settings: Settings) -> Answer<()> { Ok(engine.set_settings(settings)?) }

#[command(async)]
pub fn set_keybindings(engine: E, keybindings: Keybindings) -> Answer<()> { Ok(engine.set_keybindings(&keybindings)?) }

#[command(async)]
pub fn set_theme(engine: E, css: String) -> Answer<()> { Ok(engine.set_theme(&css)?) }

/// The account of an address, its servers looked for.
#[command(async)]
pub fn suggest_account(engine: E, email: String) -> Suggestion { engine.suggest(&email) }

/// The account tried, saved and followed.
#[command(async)]
pub fn save_account(engine: E, was: Option<String>, account: Account, password: String) -> Answer<()> {
    let name = account.name.clone();
    engine.save_account(was.as_deref(), account, &password)?;
    engine.watch(&name);
    Ok(())
}

#[command(async)]
pub fn test_account(engine: E, service: Service, was: Option<String>, account: Account, password: String) -> Answer<()> { Ok(engine.test_account(service, was.as_deref(), &account, &password)?) }

#[command(async)]
pub fn test_contacts(engine: E, server: CardServer, password: String) -> Answer<()> { Ok(engine.test_contacts(&server, &password)?) }

#[command(async)]
pub fn remove_account(engine: E, name: String) -> Answer<()> { Ok(engine.remove_account(&name)?) }

#[command(async)]
pub fn save_signature(engine: E, was: Option<String>, name: String, text: String) -> Answer<String> { Ok(engine.save_signature(was.as_deref(), &name, &text)?) }

#[command(async)]
pub fn delete_signature(engine: E, file: String) -> Answer<()> { Ok(engine.delete_signature(&file)?) }

#[command(async)]
pub fn sync(engine: E) { engine.sync_all(); }

#[command(async)]
pub fn contacts(engine: E) -> Answer<Contacts> { Ok(engine.contacts()?) }

/// The server of the contacts tried and kept: how many contacts it has.
#[command(async)]
pub fn connect_contacts(engine: E, server: CardServer, password: String) -> Answer<usize> { Ok(engine.connect_contacts(server, &password)?) }

#[command(async)]
pub fn sync_contacts(engine: E) -> Answer<()> { Ok(engine.sync_contacts()?) }

#[command(async)]
pub fn new_version(engine: E) -> Answer<Option<Update>> { Ok(engine.new_version(true)?) }

#[command(async)]
pub fn save_contact(engine: E, id: Option<ContactId>, book: String, typed: Typed) -> Answer<ContactId> { Ok(engine.save_contact(id.as_ref(), &book, &typed)?) }

#[command(async)]
pub fn delete_contact(engine: E, id: ContactId) -> Answer<()> { Ok(engine.delete_contact(&id)?) }

/// The file of contacts the user chooses, read; none when they give up.
#[command(async)]
pub fn choose_import<R: Runtime>(app: AppHandle<R>, engine: E) -> Answer<Option<ImportFile>> {
    let title = texts(&engine).get("action_import_contacts").to_string();
    let Some(path) = app.dialog().file().set_title(title).add_filter("CSV", &["csv", "CSV", "txt"]).blocking_pick_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    Ok(Some(engine.read_import(&path)?))
}

#[command(async)]
pub fn import_contacts(engine: E, path: PathBuf, book: String, replace: bool) -> Answer<Imported> { Ok(engine.import_contacts(&path, &book, replace)?) }

/// The name and the text of a file of the configuration, to be changed in a tab.
#[command(async)]
pub fn edit_file(engine: E, which: ConfigFile) -> Answer<(String, String)> { Ok(engine.read_file(which, &setup(engine.clone()).theme)?) }

#[command(async)]
pub fn save_file(engine: E, which: ConfigFile, was: String, text: String) -> Answer<()> { Ok(engine.save_file(which, &was, &text)?) }

/// The files changed by hand meanwhile read again; whether there were any.
#[command(async)]
pub fn reload(engine: E) -> Answer<bool> { Ok(engine.reload()?) }

/// A link of a mail opened in the browser chosen, else in that of the system: nothing but web addresses.
#[command(async)]
pub fn open_link(engine: E, url: String) -> Answer<()> {
    if !is_web(&url) { return Err(Error::NotFound.into()); }
    let browser = engine.settings().browser;
    if !browser.is_empty() && mince_backend::browser::open(&browser, &url) { return Ok(()); }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| Error::Storage(e.to_string()).into())
}

pub fn is_web(url: &str) -> bool { ["http://", "https://"].iter().any(|s| url.get(..s.len()).is_some_and(|u| u.eq_ignore_ascii_case(s))) }

#[command(async)]
pub fn quit<R: Runtime>(app: AppHandle<R>) { super::leave(&app); }
