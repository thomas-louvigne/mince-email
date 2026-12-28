# Mince Email — notes for working on the code

A mail client (IMAP, SMTP, several accounts) in Rust: a window (Tauri + Leptos)
and a terminal interface (ratatui). Mails are written in org-mode or Markdown.
The user speaks French: answer in French. Code, docs and readme are in English,
with a French translation of the docs and of the interface.

## Where things go

- `core/`: pure functions, no I/O, shared by everything (it compiles to
  WebAssembly). **New logic goes here first**, with its unit tests.
- `backend/`: IMAP, SMTP, CardDAV, the SQLite cache, the synced folder, the keyring. No interface.
- `app/`: the program: Tauri commands (thin, over `backend`) and the terminal interface.
- `ui/`: the window (Leptos).

Every file starts with `//!` saying what it holds: `grep -m1 '^//!' -r core/src`
maps a folder without reading it.

## Rules

- **No code file over 500 lines.** One nearing it is split by theme before
  anything is added: `foo.rs` + `foo/bar.rs`, tests in `foo/tests.rs`.
- One responsibility per module; logic apart from I/O, so it is tested without a
  network, a terminal or a window. Network code sits behind a trait with a fake for the tests.
- New behaviour and bug fixes come with their tests. The line coverage of `core`
  and `backend` stays above the threshold of `scripts/check.sh`.
- No dead code: what was copied from Orgamnesia and is not used here is removed.
- Parity: everything works in the window **and** the terminal.
- **No popup**, modal or dialog, in the window or the terminal: things happen where they are shown (a name is changed in its line), in a tab, or in a place of the page. Those that remain go when what they do is worked on.
- Every text of the interface goes through the translations (English and French).
- A setting missing from a YAML file means its default, never an error.
- Received HTML is untrusted: cleaned, no scripts, remote images blocked by default.
- Passwords live in the system's keyring, never in a file nor in the logs.
- Never commit unless asked; never push.

## Two modes

Say which one in a word when starting. The user may impose one ("petite" or
"grande amélioration"); in doubt, small, and go to large if the change turns out to be one.

**Small improvement**: a look, a text, a local fix; a few files, no change of data.

- Look for the exact thing (`class="dot"`, the name of a function), not for a common
  word: `label` also brings every `aria-label`. The lines of `ui/` are long: read few of them.
- Both interfaces are still changed, with the tests the change touches.
- Check only what changed: `cargo test -p <crate> <module>` for the Rust code,
  `scripts/check-window.sh` for the window (about 40 s), then look at one screenshot
  in `target/window`.
- Rust changed in several crates: `scripts/check.sh --quick` (file size, lints, tests).
- No full `check.sh`, even before a commit, no coverage, no release build unless asked.

**Large improvement**: a new feature, several modules, or anything touching the
storage, the sync, the sending, the passwords or the cleaning of HTML, even in one line.

- Say the plan in a few lines first.
- `scripts/check.sh`, whole and not `--quick`, before saying it is done.

In both: never several test suites at the same time: some tests wait for a
limited time and fail on a busy computer.
