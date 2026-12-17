//! The terminal itself: taken over and given back, its clipboard.

use crossterm::event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture};
use crossterm::event::{KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags};
use crossterm::{clipboard::CopyToClipboard, execute, terminal::supports_keyboard_enhancement};
use std::io::stdout;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Whether the keys are told apart as below, to undo it.
static ENHANCED: AtomicBool = AtomicBool::new(false);

/// The terminal taken over; keys told apart as the window tells them
/// (Ctrl+Shift+A, Ctrl+Enter) where the terminal can (kitty's protocol).
pub fn init() -> ratatui::DefaultTerminal {
    let terminal = ratatui::init();
    let enhanced = supports_keyboard_enhancement().unwrap_or(false)
        && execute!(stdout(), PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)).is_ok();
    ENHANCED.store(enhanced, Relaxed);
    let _ = execute!(stdout(), EnableMouseCapture, EnableBracketedPaste);
    terminal
}

pub fn restore() {
    // Sent to a terminal without the protocol, it would be printed
    if ENHANCED.swap(false, Relaxed) { let _ = execute!(stdout(), PopKeyboardEnhancementFlags); }
    let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste);
    ratatui::restore();
}

/// `text` put on the clipboard of the system, by the terminal (OSC 52).
pub fn copy(text: &str) -> std::io::Result<()> { execute!(stdout(), CopyToClipboard::to_clipboard_from(text)) }
