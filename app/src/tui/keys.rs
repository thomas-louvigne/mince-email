//! A key pressed, written as the shortcuts write it (`ctrl+shift+k`).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// `None` for a key no shortcut names.
pub fn token(key: &KeyEvent) -> Option<String> {
    let name = match key.code {
        KeyCode::Char(' ') => "space".into(),
        KeyCode::Char(c) => c.to_lowercase().to_string(),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Tab | KeyCode::BackTab => "Tab".into(),
        KeyCode::Esc => "Escape".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::Left => "ArrowLeft".into(),
        KeyCode::Right => "ArrowRight".into(),
        KeyCode::Up => "ArrowUp".into(),
        KeyCode::Down => "ArrowDown".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::PageUp => "PageUp".into(),
        KeyCode::PageDown => "PageDown".into(),
        KeyCode::F(n) => format!("F{n}"),
        _ => return None,
    };
    let m = key.modifiers;
    let shift = m.contains(KeyModifiers::SHIFT) || key.code == KeyCode::BackTab || matches!(key.code, KeyCode::Char(c) if c.is_uppercase());
    let mut parts = vec![];
    if m.contains(KeyModifiers::CONTROL) { parts.push("ctrl"); }
    if shift { parts.push("shift"); }
    if m.contains(KeyModifiers::ALT) { parts.push("alt"); }
    parts.push(&name);
    Some(parts.join("+"))
}

/// The character a key types, when it is only that.
pub fn typed(key: &KeyEvent) -> Option<char> {
    match key.code {
        KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => Some(c),
        _ => None,
    }
}

#[cfg(test)]
#[test]
fn keys_as_shortcuts_write_them() {
    let key = |code, m| token(&KeyEvent::new(code, m));
    let (none, ctrl, shift) = (KeyModifiers::NONE, KeyModifiers::CONTROL, KeyModifiers::SHIFT);
    for (code, m, expected) in [(KeyCode::Char('k'), ctrl, "ctrl+k"), (KeyCode::Char('J'), ctrl | shift, "ctrl+shift+j"), (KeyCode::Char('G'), none, "shift+g"),
        (KeyCode::Left, KeyModifiers::ALT, "alt+ArrowLeft"), (KeyCode::BackTab, none, "shift+Tab"), (KeyCode::Char(' '), none, "space"), (KeyCode::F(5), none, "F5")] {
        assert_eq!(key(code, m).as_deref(), Some(expected));
    }
    assert_eq!(key(KeyCode::CapsLock, none), None);
    assert_eq!(typed(&KeyEvent::new(KeyCode::Char('é'), none)), Some('é'));
    assert_eq!(typed(&KeyEvent::new(KeyCode::Char('a'), ctrl)), None);
}
