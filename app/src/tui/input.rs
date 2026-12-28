//! A line of text typed (a field of a mail, of a form, a search): `tui-input`
//! with what this interface needs around it.

use crossterm::event::{Event, KeyEvent};
use ratatui::{layout::{Position, Rect}, style::{Modifier, Style}, text::{Line, Span}, Frame};
use tui_input::{backend::crossterm::EventHandler, InputRequest};

pub use tui_input::Input;

pub fn press(input: &mut Input, key: &KeyEvent) { input.handle_event(&Event::Key(*key)); }

/// Text pasted, on one line.
pub fn paste(input: &mut Input, text: &str) {
    for c in text.chars() { input.handle(InputRequest::InsertChar(if c.is_control() { ' ' } else { c })); }
}

/// Lines to fill, by the key of their names, with the cursor on one.
#[derive(Clone)]
pub struct Fields { pub list: Vec<(&'static str, Input)>, pub at: usize }

impl Fields {
    pub fn new(fields: &[(&'static str, &str)]) -> Self { Self { list: fields.iter().map(|(k, v)| (*k, Input::from(*v))).collect(), at: 0 } }

    pub fn value(&self, i: usize) -> String { self.list.get(i).map(|(_, f)| f.value().to_string()).unwrap_or_default() }

    /// The field `i` as it is drawn: not a password.
    pub fn shown(&self, i: usize) -> Input {
        let (key, field) = &self.list[i];
        if key.contains("password") { Input::new("•".repeat(field.value().chars().count())).with_cursor(field.cursor()) } else { field.clone() }
    }

    /// The cursor is on the last one: Enter is done.
    pub fn on_last(&self) -> bool { self.at + 1 == self.list.len() }

    pub fn paste(&mut self, text: &str) { paste(&mut self.list[self.at].1, text); }

    /// To another field; false for a key of the field itself.
    pub fn step(&mut self, key: &KeyEvent) -> bool {
        use crossterm::event::KeyCode::*;
        match key.code {
            Enter | Down | Tab => self.at = (self.at + 1).min(self.list.len() - 1),
            Up | BackTab => self.at = self.at.saturating_sub(1),
            _ => return false,
        }
        true
    }

    /// A key: to another field, else in this one.
    pub fn key(&mut self, key: &KeyEvent) { if !self.step(key) { press(&mut self.list[self.at].1, key); } }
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

/// The same, its place underlined: an empty one is seen too.
pub fn draw_field(f: &mut Frame, area: Rect, label: Span<'static>, input: &Input, cursor: bool) {
    let before = (label.width() as u16).min(area.width);
    draw(f, area, label, input, cursor);
    f.buffer_mut().set_style(Rect { x: area.x + before, width: area.width - before, height: area.height.min(1), ..area }, Modifier::UNDERLINED);
}

#[cfg(test)]
#[test]
fn pasted_on_one_line() {
    let mut i = Input::from("é");
    paste(&mut i, "a\nb");
    press(&mut i, &KeyEvent::from(crossterm::event::KeyCode::Backspace));
    assert_eq!(i.value(), "éa ");
}
