# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(A Tauri window on the desktop, drawn by Leptos and CSS. The terminal interface has the same functions.)

## Users
Someone at ease with the keyboard and with org-mode or Markdown, who sorts many mails quickly: archive, answer shortly, go to the next one. They have several mail accounts and want to handle them at the same time.

## Product Purpose
Receive, sort, write and send the mails of several accounts (IMAP, SMTP), in a window or a terminal. Success: the inbox of every account emptied fast, without leaving the keyboard.

## Positioning
Mails are written in org-mode or Markdown, and are also files in a folder the user syncs themselves.

## Operating Context
A desktop window, open all day beside an editor and a terminal. Folders, conversations, attachments, drafts, a list of commands, shortcuts in three profiles.

## Capabilities and Constraints
- Everything works in the window and in the terminal.
- Columns of frames the user moves, hides and resizes: kept.
- Themes are CSS files of colours; the five built in (day, night, paper, fjord, contrast) keep their colours. Others may be added.
- Text in English and French, through the translation files.
- Received HTML is untrusted; its remote images are blocked by default.
- No hosted asset: fonts and icons ship with the program.

## Product Principles
- The list is where the time is spent: what matters in a mail is read without opening it.
- Which account a mail belongs to is always visible, never guessed.
- The keyboard first, and every command discoverable with the mouse.

## Accessibility & Inclusion
Text contrast of at least 4.5:1 in every theme; everything reachable by the keyboard.
