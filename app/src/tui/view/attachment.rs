//! The attachment under the cursor, drawn in the place of the mail.

use super::{block, DIM};
use crate::tui::attachments::Picture;
use crate::tui::state::{App, Focus};
use mince_core::keybindings::display;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use ratatui_image::StatefulImage;

pub fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    let name = app.attachment().map(|a| a.name.clone()).unwrap_or_default();
    let key = app.kb.of("save_attachments").first().map(|k| display(k)).unwrap_or_default();
    let b = block(name, false).title_bottom(format!(" {key} {} ", app.t("save")));
    let inside = b.inner(area);
    f.render_widget(b, area);
    // A click there goes back to the mail
    app.areas.push((inside, Focus::Reader));
    let failed = app.texts.get("no_preview").to_string();
    match app.looked.as_mut().map(|l| &mut l.picture) {
        Some(Picture::Drawn(picture)) => f.render_stateful_widget(StatefulImage::default(), inside, picture.as_mut()),
        Some(Picture::Failed) => f.render_widget(Paragraph::new(Line::styled(failed, DIM)).centered(), inside),
        Some(Picture::Awaited) | None => f.render_widget(Paragraph::new(Line::styled("…", DIM)).centered(), inside),
    }
}
