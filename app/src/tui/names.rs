//! The contacts proposed under a recipient being typed.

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
#[derive(Default)]
pub struct Names { field: usize, list: Vec<String>, at: Option<usize> }

impl Compose {
    /// Those shown: of the field with the cursor.
    fn names_shown(&mut self) -> Option<&mut Names> { let field = self.field; Some(&mut self.names).filter(|n| !n.list.is_empty() && Some(n.field) == field) }

    /// The one chosen put in the field; false when there is none.
    pub fn take_name(&mut self) -> bool {
        let Some(n) = self.names_shown() else { return false };
        let (field, name) = (n.field, n.at.and_then(|at| n.list.get(at).cloned()));
        self.names = Names::default();
        let Some(name) = name else { return false };
        self.fields[field] = completed(self.fields[field].value(), &name).into();
        true
    }

    /// A key of the list; false when it is not for it.
    pub fn names_key(&mut self, key: &KeyEvent) -> bool {
        let Some(n) = self.names_shown() else { return false };
        let last = n.list.len() - 1;
        match key.code {
            KeyCode::Down => n.at = Some(n.at.map_or(0, |at| if at == last { 0 } else { at + 1 })),
            KeyCode::Up => n.at = Some(n.at.map_or(last, |at| at.checked_sub(1).unwrap_or(last))),
            KeyCode::Esc => self.names = Names::default(),
            KeyCode::Enter => return self.take_name(),
            // Then to the next field
            KeyCode::Tab => { self.take_name(); return false; }
            _ => return false,
        }
        true
    }

    /// Under its field, over what is there.
    pub fn draw_names(&self, f: &mut Frame, inside: Rect) {
        let n = &self.names;
        let Some(row) = self.rows().iter().position(|r| *r == n.field).filter(|_| self.field == Some(n.field) && !n.list.is_empty()) else { return };
        let width = n.list.iter().map(|l| Line::from(l.as_str()).width()).max().unwrap_or(0) as u16 + 2;
        let area = Rect { x: inside.x + 4, y: inside.y + row as u16 + 1, width, height: n.list.len() as u16 }.intersection(inside);
        let base = Style::new().fg(Color::White).bg(Color::DarkGray);
        let lines: Vec<Line> = n.list.iter().enumerate().map(|(i, l)| Line::styled(format!(" {l} "), if n.at == Some(i) { base.add_modifier(Modifier::REVERSED) } else { base })).collect();
        f.render_widget(Clear, area);
        f.render_widget(Paragraph::new(lines).style(base), area);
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
