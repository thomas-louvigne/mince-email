//! The shortcuts of the built-in profiles.

use super::{Bindings, Tables};

mod emacs;
mod vi;

type Pairs = &'static [(&'static str, &'static [&'static str])];

fn bindings(pairs: Pairs) -> Bindings {
    pairs.iter().map(|(id, keys)| (id.to_string(), keys.iter().map(|k| k.to_string()).collect())).collect()
}

pub(super) fn tables(preset: &str) -> Tables {
    let [app, mail, compose, editor, vi]: [Pairs; 5] = match preset {
        "emacs" => [emacs::APP, emacs::MAIL, emacs::COMPOSE, emacs::EDITOR, &[]],
        "vi" => [vi::APP, vi::MAIL, vi::COMPOSE, EDITOR, vi::NORMAL],
        _ => [APP, MAIL, COMPOSE, EDITOR, &[]],
    };
    Tables { app: bindings(app), mail: bindings(mail), compose: bindings(compose), editor: bindings(editor), vi: bindings(vi) }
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
    ("open_settings", &["ctrl+,"]),
    ("show_shortcuts", &["F1"]),
    ("close", &["ctrl+w"]),
    ("quit", &["ctrl+q"]),
];

const COMPOSE: Pairs = &[
    ("send", &["ctrl+Enter"]),
    ("save_draft", &["ctrl+s"]),
    ("attach", &["ctrl+shift+a"]),
    ("toggle_html", &["ctrl+shift+h"]),
    ("toggle_format", &["ctrl+shift+m"]),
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
    ("archive", &["a"]),
    ("move_mail", &["m"]),
    ("toggle_read", &["r"]),
    ("toggle_star", &["s"]),
    ("save_as_file", &["ctrl+s"]),
    ("save_attachments", &["ctrl+shift+s"]),
    ("load_images", &["i"]),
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
    ("promote_subtree", &["shift+alt+ArrowLeft"]),
    ("demote_subtree", &["shift+alt+ArrowRight"]),
    ("move_line_up", &["alt+ArrowUp"]),
    ("move_line_down", &["alt+ArrowDown"]),
];
