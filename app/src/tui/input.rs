//! A line of text typed (a field of a mail, of a form, a search): `tui-input`
//! with what this interface needs around it.

use crossterm::event::{Event, KeyEvent};
use ratatui::{layout::{Position, Rect}, style::Style, text::{Line, Span}, Frame};
use tui_input::{backend::crossterm::EventHandler, InputRequest};

pub use tui_input::Input;

pub fn press(input: &mut Input, key: &KeyEvent) { input.handle_event(&Event::Key(*key)); }

/// Text pasted, on one line.
pub fn paste(input: &mut Input, text: &str) {
    for c in text.chars() { input.handle(InputRequest::InsertChar(if c.is_control() { ' ' } else { c })); }
}

/// The line drawn after `label`, scrolled to keep the cursor in view; `cursor`:
/// it has the keyboard.
pub fn draw(f: &mut Frame, area: Rect, label: Span<'static>, input: &Input, cursor: bool) {
    let before = label.width() as u16;
    let room = area.width.saturating_sub(before);
    let line = Rect { height: area.height.min(1), ..area };
    let scroll = if cursor { input.visual_scroll(room.saturating_sub(1) as usize) } else { 0 };
    f.render_widget(Line::from(label), line);
    let value = Line::from(Span::styled(input.value().to_string(), Style::new()));
    f.render_widget(super::view::shift(value, scroll), Rect { x: area.x + before.min(area.width), width: room, ..line });
    if cursor { f.set_cursor_position(Position::new(area.x + before + (input.visual_cursor() - scroll) as u16, area.y)); }
}

#[cfg(test)]
#[test]
fn pasted_on_one_line() {
    let mut i = Input::from("é");
    paste(&mut i, "a\nb");
    press(&mut i, &KeyEvent::from(crossterm::event::KeyCode::Backspace));
    assert_eq!(i.value(), "éa ");
}
