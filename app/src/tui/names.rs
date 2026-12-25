//! What is proposed under a field being typed: contacts, labels.

use super::compose::Compose;
use super::state::App;
use crossterm::event::{KeyCode, KeyEvent};
use mince_core::contact::suggest::{completed, is_chosen, suggestions};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};
use ratatui::Frame;

/// Those of one field, and the one chosen.
#[derive(Clone, Default)]
pub struct Names { pub field: usize, pub list: Vec<String>, pub at: Option<usize> }

/// What a key did to the list.
pub enum Pressed {
    /// It is not for the list.
    Not,
    Done,
    /// This one is taken; `then`: the key also goes on, to the next field.
    Taken { name: String, then: bool },
}

impl Names {
    pub fn is_shown(&self, field: usize) -> bool { !self.list.is_empty() && self.field == field }

    /// A key while they are shown.
    pub fn key(&mut self, key: &KeyEvent) -> Pressed {
        let Some(last) = self.list.len().checked_sub(1) else { return Pressed::Not };
        match key.code {
            KeyCode::Down => self.at = Some(self.at.map_or(0, |at| if at == last { 0 } else { at + 1 })),
            KeyCode::Up => self.at = Some(self.at.map_or(last, |at| at.checked_sub(1).unwrap_or(last))),
            KeyCode::Esc => *self = Names::default(),
            KeyCode::Enter | KeyCode::Tab => {
                let mut was = std::mem::take(self);
                return was.at.filter(|at| *at <= last).map_or(Pressed::Not, |at| Pressed::Taken { name: was.list.swap_remove(at), then: key.code == KeyCode::Tab });
            }
            _ => return Pressed::Not,
        }
        Pressed::Done
    }

    /// Under its field, which is at `x`, `y`, over what is there.
    pub fn draw(&self, f: &mut Frame, (x, y): (u16, u16), inside: Rect) {
        let width = self.list.iter().map(|l| Line::from(l.as_str()).width()).max().unwrap_or(0) as u16 + 2;
        let area = Rect { x, y: y + 1, width, height: self.list.len() as u16 }.intersection(inside);
        let base = Style::new().fg(Color::White).bg(Color::DarkGray);
        let lines: Vec<Line> = self.list.iter().enumerate().map(|(i, l)| Line::styled(format!(" {l} "), if self.at == Some(i) { base.add_modifier(Modifier::REVERSED) } else { base })).collect();
        f.render_widget(Clear, area);
        f.render_widget(Paragraph::new(lines).style(base), area);
    }
}

impl Compose {
    /// The one chosen put in the field, before the next one.
    pub fn take_name(&mut self) { self.names_key(&KeyEvent::from(KeyCode::Tab)); }

    /// A key of the list; false when it is not for it, or goes on after it.
    pub fn names_key(&mut self, key: &KeyEvent) -> bool {
        let Some(field) = self.field.filter(|f| self.names.is_shown(*f)) else { return false };
        match self.names.key(key) {
            Pressed::Not => false,
            Pressed::Done => true,
            Pressed::Taken { name, then } => { self.fields[field] = completed(self.fields[field].value(), &name).into(); !then }
        }
    }

    pub fn draw_names(&self, f: &mut Frame, inside: Rect) {
        let Some(field) = self.field.filter(|f| self.names.is_shown(*f)) else { return };
        let Some(row) = self.rows().iter().position(|r| *r == field) else { return };
        self.names.draw(f, (inside.x + 4, inside.y + row as u16), inside);
    }
}

impl App {
    /// Those that fit what was just typed in a field of recipients.
    pub fn propose_names(&mut self) {
        let Some(c) = &mut self.compose else { return };
        let Some(field) = c.field.filter(|f| *f < 3) else { return };
        let typed = c.fields[field].value();
        c.names = Names { field, list: suggestions(&self.cards.data.all, typed), at: is_chosen(typed).then_some(0) };
    }
}
