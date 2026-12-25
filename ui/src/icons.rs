//! The icons, drawn with one stroke, and the marker of an account.

use crate::state::Ctx;
use leptos::prelude::*;
use mince_core::account::{line, LINES};

fn path(name: &str) -> &'static str {
    match name {
        "compose" => "M4 20h4L19 9l-4-4L4 16zM13 7l4 4",
        "search" => "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5",
        "inboxes" => "M4 13l3-8h10l3 8v6H4zM4 13h5l1 3h4l1-3h5",
        "starred" | "toggle_star" => "M12 4l2.4 5.2 5.6.7-4.1 3.9 1 5.6-4.9-2.8-4.9 2.8 1-5.6L4 9.9l5.6-.7z",
        "drafts" => "M6 3h8l4 4v14H6zM14 3v4h4",
        "archive" => "M4 5h16v4H4zM6 9v10h12V9M10 13h4",
        "delete_mail" | "delete_all_spam" | "empty_trash" => "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13",
        "reply" | "answered" => "M10 6L4 12l6 6M4 12h9a7 7 0 0 1 7 7",
        "reply_all" => "M7 6l-5 6 5 6M13 6l-6 6 6 6M7 12h7a7 7 0 0 1 7 7",
        "forward" => "M14 6l6 6-6 6M20 12h-9a7 7 0 0 0-7 7",
        "move_mail" => "M3 6h6l2 3h10v10H3z",
        "spam" | "failed" => "M8 3h8l5 5v8l-5 5H8l-5-5V8zM12 7.5v5.5M12 16v.5",
        "new_folder" => "M3 6h6l2 3h10v10H3zM12 11.5v5M9.5 14h5",
        "tag_mail" => "M4 4h8l8.5 8.5-8 8L4 12zM8.5 8.5h.01",
        "not_spam" => "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM8.5 11.5l2.5 2.5 4.5-4.5",
        "mark_unread" => "M3 6h18v12H3zM3 6l9 7 9-7",
        "toggle_read" | "mark_read" => "M3 8l9-5 9 5v11H3zM3 8l9 6 9-6",
        "bold" => "M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z",
        "italic" => "M10 5h7M7 19h7M14 5l-4 14",
        "underline" => "M7 4v7a5 5 0 0 0 10 0V4M5 20h14",
        "strikethrough" => "M4 12h16M16.5 7.5C16 5.5 14.3 4.5 12 4.5c-2.5 0-4.3 1.2-4.3 3.2 0 1.6 1 2.6 2.8 3.3M7.5 16c.4 2.2 2.2 3.5 4.7 3.5 2.6 0 4.5-1.3 4.5-3.5 0-.9-.3-1.6-.8-2.2",
        "bullet_list" => "M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01",
        "quote" => "M5 5v14M10 7h10M10 12h10M10 17h6",
        "insert_link" => "M10 14a4 4 0 0 0 6 .5l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-6-.5l-3 3a4 4 0 0 0 5.7 5.7l1-1",
        "insert_image" => "M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 4M15 9h.01",
        "attach" => "M8 12l6-6a3 3 0 0 1 4 4l-8 8a5 5 0 0 1-7-7l8-8",
        "add" => "M12 5v14M5 12h14",
        "send" => "M4 11l16-7-6 16-3-7z",
        "open_contacts" => "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 20a6.5 6.5 0 0 1 13 0M15.5 4.3a3.5 3.5 0 0 1 0 6.4M18 14.5a6.5 6.5 0 0 1 3.5 5.5",
        "open_settings" => "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5",
        "sync" => "M20 6v5h-5M4 18v-5h5M19 11a7.5 7.5 0 0 0-13.5-3M5 13a7.5 7.5 0 0 0 13.5 3",
        "toggle_beside" => "M4 5h16v14H4zM10 5v14",
        "import" => "M14 3H6v18h12V7zM14 3v4h4M12 17v-7M9 13l3-3 3 3",
        "save_attachments" => "M12 4v11M7 10l5 5 5-5M5 20h14",
        "show_in_folder" => "M3 6h6l2 3h10v10H3zM9 14h6M12.5 11.5L15 14l-2.5 2.5",
        "edit" => "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
        "quit" => "M12 4v8M7.5 6.5a7.5 7.5 0 1 0 9 0",
        "eye" => "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
        "check" => "M5 12.5l4.5 4.5L19 7.5",
        "fold" => "M8 5l9 7-9 7z",
        "left" => "M15 5l-7 7 7 7",
        "right" => "M9 5l7 7-7 7",
        "up" => "M5 15l7-7 7 7",
        "down" => "M5 9l7 7 7-7",
        "more" => "M5 12h.01M12 12h.01M19 12h.01",
        _ => "M6 6l12 12M18 6L6 18",
    }
}

pub fn icon(name: &str) -> impl IntoView + use<> {
    view! { <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d=path(name)/></svg> }
}

/// The colour of the account `name`, for a style.
pub fn color(ctx: Ctx, name: &str) -> String { format!("--line: var(--{})", LINES[ctx.setup.with(|s| line(&s.accounts, name))]) }

/// The ring that stands for an account; it turns while its mails are fetched.
pub fn ring(ctx: Ctx, name: String) -> impl IntoView {
    let color = { let name = name.clone(); move || color(ctx, &name) };
    view! { <i class="ring" class:syncing=move || ctx.syncing.with(|s| s.contains(&name)) style=color></i> }
}
