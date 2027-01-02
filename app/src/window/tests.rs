//! The commands, asked as the window asks them.

use super::*;
use mince_backend::config::Paths;
use mince_backend::testing::{message, pictures, Fake, Memory, MIXED, PDF};
use mince_core::account::Account;
use mince_core::compose::Draft;
use mince_core::mail::{Envelope, Folder};
use mince_core::wire::{Opened, Saved, Setup};
use mince_core::Settings;
use serde::de::DeserializeOwned;
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY};

struct Bench { dir: tempfile::TempDir, fake: Fake, engine: Arc<Engine>, events: Receiver<Event>, window: tauri::WebviewWindow<MockRuntime>, _app: tauri::App<MockRuntime> }

fn bench() -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let fake = Fake::new();
    fake.world().put("INBOX", message("<a@x>", "Lunch", "Noon?"));
    fake.world().put("INBOX", MIXED.to_vec());
    let at = |name: &str| dir.path().join(name);
    let (tx, events) = std::sync::mpsc::channel();
    let engine = Engine::new(Paths { config: at("c"), cache: at("k"), folder: at("Mails"), downloads: at("Downloads") }, Box::new(Memory::default()), Box::new(fake.clone()), tx).unwrap();
    let app = mock_builder().manage(engine.clone()).invoke_handler(commands::handler()).build(mock_context(noop_assets())).unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    let b = Bench { dir, fake, engine, events, window, _app: app };
    b.engine.set_settings(Settings { undo_send_seconds: 0, ..Settings::default() }).unwrap();
    let account = Account { name: "work".into(), ..Account::guess("me@x.org") };
    b.ask::<()>("save_account", Args::new().with("was", None::<String>).with("account", &account).with("password", "secret")).unwrap();
    b.ask::<()>("sync", Args::new()).unwrap();
    b
}

/// The arguments of a command.
struct Args(tauri::ipc::InvokeBody);

impl Args {
    fn new() -> Self { Self(tauri::ipc::InvokeBody::Json(serde_json::json!({}))) }
    fn with(mut self, name: &str, value: impl serde::Serialize) -> Self {
        if let tauri::ipc::InvokeBody::Json(all) = &mut self.0 { all[name] = serde_json::to_value(value).unwrap(); }
        self
    }
}

impl Bench {
    fn ask<T: DeserializeOwned>(&self, cmd: &str, args: Args) -> Result<T, serde_json::Value> {
        let request = tauri::webview::InvokeRequest {
            cmd: cmd.into(), callback: tauri::ipc::CallbackFn(0), error: tauri::ipc::CallbackFn(1),
            url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
            body: args.0, headers: Default::default(), invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(&self.window, request).map(|b| b.deserialize().unwrap())
    }

    fn mails(&self) -> Vec<Envelope> {
        self.ask("mails", Args::new().with("source", mince_core::wire::Source::Folder { account: "work".into(), name: "INBOX".into() })).unwrap()
    }
}

#[test]
fn a_mail_read_answered_and_sent() {
    let b = bench();
    let lunch = b.mails().into_iter().find(|e| e.subject == "Lunch").unwrap();
    let opened: Opened = b.ask("read", Args::new().with("id", &lunch.id).with("images", false)).unwrap();
    assert_eq!((opened.mail.text.trim(), opened.thread.len()), ("Noon?", 1));
    let mut draft: Draft = b.ask("reply", Args::new().with("id", &lunch.id).with("all", false)).unwrap();
    assert!(draft.body.contains("Noon?"));
    draft.body.insert_str(0, "Yes");
    let file: String = b.ask("save_draft", Args::new().with("file", None::<String>).with("draft", &draft)).unwrap();
    assert_eq!(b.ask::<Vec<Saved>>("drafts", Args::new()).unwrap().len(), 1);
    assert!(b.ask::<bool>("send", Args::new().with("file", &file).with("draft", &draft)).unwrap());
    assert!(b.ask::<Vec<Saved>>("drafts", Args::new()).unwrap().is_empty());
    b.ask::<()>("mark_read", Args::new().with("id", &lunch.id)).unwrap();
    assert!(b.ask::<bool>("act", Args::new().with("ids", [&lunch.id]).with("action", mince_core::wire::Action::Archive)).unwrap());
    assert_eq!(b.mails().len(), 1);
    let found: Vec<Envelope> = b.ask("mails", Args::new().with("source", mince_core::wire::Source::Search("noon".into()))).unwrap();
    assert!(!found.is_empty());
    let undone = b.ask::<Option<mince_core::wire::Undone>>("undo", Args::new()).unwrap().unwrap();
    assert_eq!((undone.key.as_str(), undone.mails.len()), ("undone", 1));
    assert_eq!(b.mails().len(), 2);
}

#[test]
fn files_and_folders() {
    let b = bench();
    let all = b.mails().into_iter().find(|e| e.subject == "All").unwrap().id;
    let paths: Vec<String> = b.ask("save_attachments", Args::new().with("id", &all).with("index", 0).with("dir", b.dir.path().join("Chosen"))).unwrap();
    assert_eq!((std::fs::read(&paths[0]).unwrap(), paths.len()), (b"note".to_vec(), 1));
    assert_eq!(b.ask::<()>("show_in_folder", Args::new().with("path", b.dir.path().join("gone"))).unwrap_err()["key"], "error_not_found");
    assert_eq!(b.ask::<String>("preview_attachment", Args::new().with("id", &all).with("index", 0)).unwrap_err()["key"], "no_preview");
    assert!(std::path::Path::new(&b.ask::<String>("keep", Args::new().with("id", &all)).unwrap()).exists());
    let draft: Draft = b.ask("forward", Args::new().with("id", &all)).unwrap();
    assert_eq!(draft.attachments.len(), 1);
    assert_eq!(b.ask::<Vec<Folder>>("folders", Args::new()).unwrap().len(), 4);
    let file: String = b.ask("save_draft", Args::new().with("file", None::<String>).with("draft", &draft)).unwrap();
    b.ask::<()>("delete_draft", Args::new().with("file", file)).unwrap();
    // A failure comes with the key of its text
    assert_eq!(b.ask::<()>("delete_draft", Args::new().with("file", "../x")).unwrap_err()["key"], "error_not_found");
}

#[test]
fn the_images_of_a_sender() {
    let b = bench();
    let id = b.mails().into_iter().find(|e| e.subject == "All").unwrap().id;
    assert_eq!(b.ask::<String>("always_show_images", Args::new().with("id", &id)).unwrap(), "ann@x.org");
    assert!(!b.ask::<Opened>("read", Args::new().with("id", &id).with("images", false)).unwrap().mail.blocked_images);
}

#[test]
fn an_attachment_drawn() {
    let b = bench();
    let mail = mince_backend::parse::mail(Default::default(), &pictures(), false);
    assert_eq!(mail.attachments.iter().map(|a| a.preview().is_some()).collect::<Vec<_>>(), [true, true, true, false]);
    b.fake.world().put("INBOX", pictures());
    b.ask::<()>("sync", Args::new()).unwrap();
    let id = b.mails().into_iter().find(|e| e.subject == "Photos").unwrap().id;
    let address: String = b.ask("preview_attachment", Args::new().with("id", &id).with("index", 1)).unwrap();
    assert!(address.starts_with("data:image/png;base64,"));
}

#[test]
fn the_setup_follows_the_settings() {
    let b = bench();
    let s: Setup = b.ask("setup", Args::new()).unwrap();
    assert!(s.theme.contains("--bg") && s.accounts.len() == 1 && s.wrong.is_none());
    b.ask::<()>("set_settings", Args::new().with("settings", Settings { theme: "night".into(), language: "fr".into(), ..s.settings })).unwrap();
    let night: Setup = b.ask("setup", Args::new()).unwrap();
    assert!(night.theme != s.theme && night.texts.get("action_reply") == "Répondre");
    b.ask::<()>("set_theme", Args::new().with("css", ":root { --bg: #123; }")).unwrap();
    b.ask::<()>("set_keybindings", Args::new().with("keybindings", &s.keybindings)).unwrap();
    let own: Setup = b.ask("setup", Args::new()).unwrap();
    assert!(own.theme.contains("#123") && own.settings.keybindings == "custom");
    assert!(b.dir.path().join("c/themes/custom.css").exists());
    b.ask::<()>("remove_account", Args::new().with("name", "work")).unwrap();
    assert_eq!(b.ask::<Draft>("new_draft", Args::new().with("account", "")).unwrap_err()["key"], "error_no_account");
}

#[test]
fn contacts_of_a_server() {
    use mince_core::contact::{CardServer, ContactId, Contacts, Typed};
    let b = bench();
    let connect = |password: &str| b.ask::<usize>("connect_contacts", Args::new().with("server", CardServer::typed("dav.org", "me")).with("password", password));
    assert_eq!(connect("no").unwrap_err()["key"], "error_login");
    assert_eq!(connect("secret"), Ok(0));
    let typed = Typed { first: "Ann".into(), emails: "ann@x.org".into(), ..Typed::default() };
    let path = b.engine.paths.config.join("in.csv");
    std::fs::write(&path, "name\nZoé").unwrap();
    let done: mince_core::contact::Imported = b.ask("import_contacts", Args::new().with("path", &path).with("book", "https://dav.org/books/me/main/").with("replace", false)).unwrap();
    assert_eq!((done.added, done.removed), (1, 0));
    let id: ContactId = b.ask("save_contact", Args::new().with("id", None::<ContactId>).with("book", "").with("typed", &typed)).unwrap();
    b.ask::<()>("sync_contacts", Args::new()).unwrap();
    let all: Contacts = b.ask("contacts", Args::new()).unwrap();
    assert_eq!((all.all[0].name.as_str(), &all.all[0].id, all.books.len()), ("Ann", &id, 2));
    b.ask::<()>("delete_contact", Args::new().with("id", &id)).unwrap();
    assert_eq!(b.ask::<Contacts>("contacts", Args::new()).unwrap().all.len(), 1);
    assert!(b.events.try_iter().any(|e| told(&b.engine, e, |_, _| ()) == Told::Contacts));
}

#[test]
fn a_folder_marked_read() {
    let b = bench();
    b.engine.sync_all();
    let mark = |read: bool| b.ask::<(usize, bool)>("mark_all", Args::new().with("account", "work").with("name", "INBOX").with("read", read)).unwrap();
    mark(true);
    assert_eq!(mark(true), (0, false));
    assert!(mark(false).0 > 0);
}

#[test]
fn the_rules_written_then_applied() {
    let b = bench();
    b.engine.sync_all();
    let (name, was): (String, String) = b.ask("edit_file", Args::new().with("which", "Rules")).unwrap();
    assert_eq!(name, "rules.yaml");
    b.ask::<()>("save_file", Args::new().with("which", "Rules").with("was", was).with("text", "- when: de:ann\n  do: star")).unwrap();
    let apply = |name: &str| b.ask::<(usize, bool)>("apply_rules", Args::new().with("account", "work").with("name", name));
    let (count, undoable) = apply("INBOX").unwrap();
    assert!(count > 0 && undoable);
    assert_eq!(apply("Trash").unwrap_err()["key"], "error_rules_folder");
}

#[test]
fn an_image_put_in_the_mail_is_drawn() {
    let b = bench();
    let path = b.engine.paths.config.join("a.png");
    std::fs::write(&path, mince_backend::testing::picture(1600, 400)).unwrap();
    let (address, width, height): (String, u32, u32) = b.ask("preview_file", Args::new().with("path", &path)).unwrap();
    assert_eq!((address.starts_with("data:image/png"), width, height), (true, 800, 200));
    assert_eq!(b.ask::<(String, u32, u32)>("preview_file", Args::new().with("path", b.engine.paths.config.join("settings.yaml"))).unwrap_err()["key"], "no_preview");
}

#[test]
fn a_file_of_the_configuration_changed_as_text() {
    let b = bench();
    let (name, was): (String, String) = b.ask("edit_file", Args::new().with("which", "Settings")).unwrap();
    assert_eq!(name, "settings.yaml");
    let save = |was: &str, text: &str| b.ask::<()>("save_file", Args::new().with("which", "Settings").with("was", was).with("text", text));
    assert_eq!(save(&was, "beside: [").unwrap_err()["key"], "error_storage");
    save(&was, "beside: false").unwrap();
    assert!(!b.engine.settings().beside);
}

#[test]
fn only_web_links_are_opened() {
    for (url, web) in [("https://x.org", true), ("HTTP://x", true), ("file:///etc/passwd", false), ("javascript:1", false), ("é", false), ("", false)] { assert_eq!(commands::is_web(url), web, "{url}"); }
    assert_eq!(bench().ask::<()>("open_link", Args::new().with("url", "file:///x")).unwrap_err()["key"], "error_not_found");
}

#[test]
fn what_the_window_is_told() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SHOWN: AtomicUsize = AtomicUsize::new(0);
    let b = bench();
    let all: Vec<Told> = b.events.try_iter().map(|e| told(&b.engine, e, |_, _| ())).collect();
    assert!(all.contains(&Told::Changed) && all.contains(&Told::Syncing("work".into(), true)));
    let show = |_: &str, _: &str| { SHOWN.fetch_add(1, Ordering::Relaxed); };
    assert_eq!(told(&b.engine, Event::New(b.mails()), show), Told::Changed);
    b.engine.set_settings(Settings { notifications: false, ..Settings::default() }).unwrap();
    told(&b.engine, Event::New(b.mails()), show);
    assert_eq!(SHOWN.load(Ordering::Relaxed), 1);
    assert!(matches!(told(&b.engine, Event::Failed("work".into(), mince_backend::Error::NotFound), show), Told::Failed(_, f) if f.key == "error_not_found"));
}

/// The answers `scripts/check-window.sh` gives to the window in a browser.
#[test]
#[ignore = "writes a file for scripts/check-window.sh"]
fn answers_for_the_browser() {
    let b = bench();
    let ask = |cmd: &str, args: Args| b.ask::<serde_json::Value>(cmd, args).unwrap();
    let mails = ask("mails", Args::new().with("source", mince_core::wire::Source::Folder { account: "work".into(), name: "INBOX".into() }));
    let on = |m: &serde_json::Value| Args::new().with("id", &m["id"]);
    let read: Vec<_> = mails.as_array().unwrap().iter().map(|m| ask("read", on(m).with("images", false))).collect();
    let all = serde_json::json!({
        "setup": ask("setup", Args::new()), "folders": ask("folders", Args::new()), "mails": mails, "read": read,
        "reply": ask("reply", on(&mails[0]).with("all", false)), "new_draft": ask("new_draft", Args::new().with("account", "work")),
        "page": mince_backend::preview::draw(mince_core::preview::Preview::Pdf, PDF.to_vec()).and_then(|p| mince_backend::preview::address(&p)).unwrap(),
    });
    std::fs::write(std::env::var("ANSWERS").unwrap(), all.to_string()).unwrap();
}
