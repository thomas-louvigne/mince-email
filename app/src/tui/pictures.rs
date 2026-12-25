//! The images of the mail being written, drawn under the lines that show them.

use super::attachments::Picture;
use super::state::App;
use mince_backend::preview;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use ratatui_image::StatefulImage;
use std::collections::HashMap;

/// The lines an image takes, and those of the word in place of one that can't be drawn.
const HIGH: usize = 10;
const WORD: usize = 1;

#[derive(Default)]
pub struct Pictures {
    of: HashMap<String, Picture>,
    /// The images under each line shown, when it was drawn last.
    under: Vec<Vec<String>>,
}

impl Pictures {
    /// What the lines show now.
    pub fn lie(&mut self, under: Vec<Vec<String>>) { self.under = under; }

    fn high(&self, path: &str) -> usize { if matches!(self.of.get(path), Some(Picture::Failed)) { WORD } else { HIGH } }

    /// The rows of the screen that line `row` takes.
    fn room(&self, row: usize) -> usize { 1 + self.under.get(row).map_or(0, |u| u.iter().map(|p| self.high(p)).sum()) }

    /// Whether the view has an image, so that its lines are not all as high.
    pub fn any(&self) -> bool { self.under.iter().any(|u| !u.is_empty()) }

    /// How far under the line `top` the line `row` is.
    pub fn below(&self, top: usize, row: usize) -> usize { (top..row).map(|r| self.room(r)).sum() }

    /// The first line in view for `row` to be seen in `height`, with its images when they fit.
    pub fn top(&self, top: usize, row: usize, height: usize) -> usize {
        (top..row).find(|&t| self.below(t, row + 1) <= height).unwrap_or(row.max(top))
    }

    /// The line at `y` rows under the line `top`.
    pub fn line_at(&self, top: usize, mut y: usize) -> usize {
        let mut row = top;
        while y >= self.room(row) { y -= self.room(row); row += 1; }
        row
    }

    /// The images under `row`, the line itself being at the top of `area`.
    pub fn draw(&mut self, f: &mut Frame, row: usize, area: Rect, failed: &str, style: Style) {
        let mut y = 1;
        for path in self.under.get(row).cloned().unwrap_or_default() {
            let high = self.high(&path);
            let left = (area.height as usize).saturating_sub(y);
            let place = Rect { y: area.y + y as u16, height: high.min(left) as u16, ..area };
            y += high;
            if left == 0 { return; }
            match self.of.get_mut(&path) {
                Some(Picture::Drawn(p)) => f.render_stateful_widget(StatefulImage::default(), place, p.as_mut()),
                Some(Picture::Failed) => f.render_widget(Paragraph::new(Line::styled(failed.to_string(), style)), place),
                _ => f.render_widget(Paragraph::new(Line::styled("…", style)), place),
            }
        }
    }
}

impl App {
    /// The images just put in the mail drawn in the background.
    pub fn draw_pictures(&mut self) {
        let Some(c) = &mut self.compose else { return };
        let shown = c.editor.pictures(&c.draft.attachments);
        let new: Vec<String> = shown.into_iter().flatten().map(|i| c.draft.attachments[i].clone()).filter(|p| !c.pictures.of.contains_key(p)).collect();
        for path in new {
            let Some(c) = &mut self.compose else { return };
            if c.pictures.of.insert(path.clone(), Picture::Awaited).is_some() { continue; }
            let file = path.clone();
            self.job(move |_| preview::file(file.as_ref(), 800), move |app, drawn| {
                // Another mail may be written by now
                let picker = &app.picker;
                if let Some(p) = app.compose.as_mut().and_then(|c| c.pictures.of.get_mut(&path)) {
                    *p = drawn.map_or(Picture::Failed, |d| Picture::Drawn(Box::new(picker.new_resize_protocol(d))));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_images_find_their_places() {
        let mut p = Pictures::default();
        assert_eq!((p.any(), p.below(2, 5), p.line_at(2, 3), p.top(0, 4, 5)), (false, 3, 5, 0));
        p.lie(vec![vec![], vec!["a".into()], vec![], vec![]]);
        assert_eq!((p.any(), p.below(0, 2), p.below(0, 3)), (true, 2 + HIGH, 3 + HIGH));
        assert_eq!([0, 1, HIGH + 1, HIGH + 2, HIGH + 3].map(|y| p.line_at(0, y)), [0, 1, 1, 2, 3]);
        // The image is seen with its line when it fits; if not, the line at least
        assert_eq!((p.top(0, 1, HIGH + 2), p.top(0, 1, HIGH + 1), p.top(0, 1, 4), p.top(0, 3, 4)), (0, 1, 1, 2));
        p.of.insert("a".into(), Picture::Failed);
        assert_eq!(p.below(0, 2), 3);
    }
}
