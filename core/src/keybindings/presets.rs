//! The shortcuts of the built-in profiles.

use super::{Bindings, Tables};

mod emacs;
mod vi;

type Pairs = &'static [(&'static str, &'static [&'static str])];

fn bindings(pairs: Pairs) -> Bindings {
    pairs.iter().map(|(id, keys)| (id.to_string(), keys.iter().map(|k| k.to_string()).collect())).collect()
}

pub(super) fn tables(preset: &str) -> Tables {
    let [app, mail, contacts, compose, editor, vi]: [Pairs; 6] = match preset {
        "emacs" => [emacs::APP, emacs::MAIL, emacs::CONTACTS, emacs::COMPOSE, emacs::EDITOR, &[]],
        "vi" => [vi::APP, vi::MAIL, vi::CONTACTS, vi::COMPOSE, EDITOR, vi::NORMAL],
        _ => [APP, MAIL, CONTACTS, COMPOSE, EDITOR, &[]],
    };
    Tables { app: bindings(app), mail: bindings(mail), contacts: bindings(contacts), compose: bindings(compose), editor: bindings(editor), vi: bindings(vi) }
}

const APP: Pairs = &[
    ("compose", &["ctrl+n"]),
    ("search", &["ctrl+shift+f"]),
    ("command_list", &["ctrl+k"]),
    ("sync", &["F5"]),
    ("next_account", &["ctrl+PageDown"]),
    ("next_tab", &["ctrl+Tab", "alt+PageDown"]),
    ("previous_tab", &["ctrl+shift+Tab", "alt+PageUp"]),
    ("toggle_beside", &["F8"]),
    ("next_region", &["F6"]),
    ("previous_region", &["shift+F6"]),
    ("open_contacts", &["F9"]),
    ("open_settings", &["ctrl+,"]),
    ("show_shortcuts", &["F1"]),
    ("new_version", &["shift+F5"]),
    ("close", &["ctrl+w"]),
    ("quit", &["ctrl+q"]),
];

const COMPOSE: Pairs = &[
    ("send", &["ctrl+Enter"]),
    ("save_draft", &["ctrl+s"]),
    ("attach", &["ctrl+shift+a"]),
    ("toggle_html", &["ctrl+shift+h"]),
    ("insert_image", &["ctrl+alt+i"]),
    ("show_copies", &["ctrl+shift+b"]),
    ("choose_signature", &["ctrl+alt+g"]),
    ("next_sender", &["ctrl+shift+e"]),
    ("toggle_format", &["ctrl+shift+m"]),
];

const CONTACTS: Pairs = &[
    ("next_contact", &["ArrowDown"]),
    ("previous_contact", &["ArrowUp"]),
    ("first_contact", &["Home"]),
    ("last_contact", &["End"]),
    ("find_contact", &["/", "ctrl+f"]),
    ("write_to_contact", &["Enter"]),
    ("new_contact", &["n"]),
    ("edit_contact", &["e"]),
    ("delete_contact", &["Delete"]),
    ("contacts_by_label", &["l"]),
    ("import_contacts", &["i"]),
    ("contact_server", &["c"]),
];

const MAIL: Pairs = &[
    ("next_mail", &["ArrowDown"]),
    ("previous_mail", &["ArrowUp"]),
    ("first_mail", &["Home"]),
    ("last_mail", &["End"]),
    ("open_mail", &["Enter"]),
    ("open_in_tab", &["t", "ctrl+Enter"]),
    ("toggle_thread", &["space"]),
    ("scroll_mail_down", &["PageDown"]),
    ("scroll_mail_up", &["PageUp"]),
    ("reply", &["ctrl+r"]),
    ("reply_all", &["ctrl+shift+r"]),
    ("forward", &["ctrl+l"]),
    ("delete_mail", &["Delete"]),
    ("archive", &["e", "a"]),
    ("move_mail", &["m"]),
    ("tag_mail", &["l"]),
    ("not_spam", &["!"]),
    ("spam", &["shift+j"]),
    ("delete_all_spam", &["shift+Delete"]),
    ("empty_trash", &["ctrl+shift+Delete"]),
    ("new_folder", &["shift+m"]),
    ("folder_menu", &["shift+F10"]),
    ("select_mail", &["x"]),
    ("select_all_mails", &["ctrl+a"]),
    ("undo_mail", &["ctrl+z"]),
    ("toggle_read", &["r"]),
    ("mark_read", &["shift+r"]),
    ("mark_unread", &["shift+u"]),
    ("toggle_star", &["s"]),
    ("save_as_file", &["ctrl+s"]),
    ("save_attachments", &["ctrl+shift+s"]),
    ("show_in_folder", &["ctrl+shift+o"]),
    ("load_images", &["i"]),
    ("always_load_images", &["shift+i"]),
    ("find_mail", &["/"]),
];

/// The editor of the classic profile, and the insert mode of the vi one.
const EDITOR: Pairs = &[
    ("copy", &["ctrl+c"]),
    ("cut", &["ctrl+x"]),
    ("paste", &["ctrl+v"]),
    ("select_all", &["ctrl+a"]),
    ("undo", &["ctrl+z"]),
    ("redo", &["ctrl+shift+z", "ctrl+y"]),
    ("new_heading", &["shift+Enter"]),
    ("comment", &["ctrl+/", "ctrl+shift+/"]),
    ("find", &["ctrl+f", "F3"]),
    ("find_previous", &["shift+F3"]),
    ("table_next_cell", &["Tab"]),
    ("table_prev_cell", &["shift+Tab"]),
    ("insert_link", &["ctrl+l"]),
    ("insert_date", &["ctrl+;"]),
    ("insert_footnote", &["ctrl+alt+f"]),
    ("bold", &["ctrl+b"]),
    ("italic", &["ctrl+i"]),
    ("underline", &["ctrl+u"]),
    ("strikethrough", &["ctrl+shift+x"]),
    ("quote", &["ctrl+shift+q"]),
    ("bullet_list", &["ctrl+shift+l"]),
    ("promote_subtree", &["shift+alt+ArrowLeft"]),
    ("demote_subtree", &["shift+alt+ArrowRight"]),
    ("move_line_up", &["alt+ArrowUp"]),
    ("move_line_down", &["alt+ArrowDown"]),
];
