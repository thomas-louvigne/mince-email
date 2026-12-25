//! The tab of the contacts drawn.

use super::{block, cut, selected, BOLD, DIM, HERE};
use super::over::{form, PROMPT};
use crate::tui::contacts::Cards;
use crate::tui::input;
use crate::tui::state::App;
use mince_core::contact::labels::Row;
use mince_core::contact::{kind_text, Contact, Labeled};
use mince_core::keybindings::display;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, Paragraph, Wrap};
use ratatui::Frame;

pub fn draw(f: &mut Frame, app: &App, screen: Rect) {
    let cards = &app.cards;
    let [left, right] = Layout::horizontal([Constraint::Percentage(40), Constraint::Fill(1)]).areas(screen);
    list(f, app, cards, left);
    let b = block(app.t("action_open_contacts"), false);
    let inside = b.inner(right);
    f.render_widget(b, right);
    let text = cards.current().map_or_else(|| vec![Line::styled(app.t(if cards.data.server.is_set() { "contacts_choose" } else { "contacts_connect" }), DIM)], |c| card(app, c));
    let [text_area, help] = Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(inside);
    f.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), text_area);
    let keys = ["write_to_contact", "new_contact", "edit_contact", "delete_contact", "find_contact", "contacts_by_label", "contact_server"].map(|id| format!("{} {}", app.kb.of(id).first().map(|k| display(k)).unwrap_or_default(), app.t(&format!("action_{id}"))));
    f.render_widget(Paragraph::new(Line::styled(keys.join("  ·  "), DIM)).wrap(Wrap { trim: true }), help);
    if let Some(it) = &cards.form {
        let title = if it.id.is_none() { "action_new_contact" } else { "action_edit_contact" };
        let fields = it.fields.list.iter().enumerate().map(|(i, (key, _))| (app.t(key), it.fields.shown(i))).collect::<Vec<_>>();
        let at = form(f, app, &app.t(title), &fields, it.fields.at, &app.t("form_help"), vec![]);
        if it.names.is_shown(it.fields.at) { it.names.draw(f, at, screen); }
    }
}

fn list(f: &mut Frame, app: &App, cards: &Cards, area: Rect) {
    let found = cards.found();
    let b = block(format!("{} ({})", app.t("action_open_contacts"), found.len()), true);
    let inside = b.inner(area);
    f.render_widget(b, area);
    let filtered = cards.finding || !cards.filter.value().is_empty();
    let [filter, lines] = Layout::vertical([Constraint::Length(if filtered { 2 } else { 0 }), Constraint::Min(0)]).areas(inside);
    if filtered { input::draw(f, filter, PROMPT, &cards.filter, cards.finding && cards.form.is_none()); }
    if found.is_empty() { f.render_widget(Line::styled(app.t("contacts_none"), DIM), lines); return; }
    let width = lines.width as usize;
    let names = cards.rows().into_iter().map(|row| {
        let c = match row {
            Row::Label { label, count, open } => {
                let name = if label.is_empty() { app.t("contacts_no_label") } else { label };
                return Line::from(vec![Span::styled(format!("{} {}", if open { '▾' } else { '▸' }, cut(&name, width.saturating_sub(10))), BOLD), Span::styled(format!(" ({count})"), DIM)]);
            }
            Row::Contact { contact, .. } => contact,
        };
        let half = width * 55 / 100;
        let margin = if cards.by_label { "  " } else { "" };
        Line::from(vec![Span::raw(format!("{:<half$}", format!("{margin}{}", cut(c.shown(), half.saturating_sub(1 + margin.len()))))), Span::styled(cut(c.detail(), width.saturating_sub(half)), DIM)])
    });
    f.render_stateful_widget(List::new(names).highlight_style(HERE), lines, &mut selected(cards.at));
}

fn card<'a>(app: &App, c: &'a Contact) -> Vec<Line<'a>> {
    let mut lines = vec![Line::styled(c.shown(), BOLD)];
    if !c.organization.is_empty() && c.organization != c.shown() { lines.push(Line::raw(c.organization.as_str())); }
    lines.push(Line::raw(""));
    let name = |key: &str, l: &Labeled| if l.kind.is_empty() { app.t(key) } else { format!("{} ({})", app.t(key), kind_text(&l.kind).map_or(l.kind.clone(), |k| app.t(k))) };
    for (key, all) in [("contact_email", &c.emails), ("contact_phone", &c.phones), ("contact_website", &c.websites), ("contact_address", &c.addresses)] {
        for l in all { lines.push(Line::from(vec![Span::styled(format!("{}: ", name(key, l)), DIM), Span::raw(l.value.replace('\n', ", "))])); }
    }
    for (key, value) in [("contact_nickname", &c.nickname), ("contact_job", &c.job), ("contact_birthday", &c.birthday)] {
        if !value.is_empty() { lines.push(Line::from(vec![Span::styled(format!("{}: ", app.t(key)), DIM), Span::raw(value.as_str())])); }
    }
    if !c.labels.is_empty() { lines.push(Line::from(vec![Span::styled(format!("{}: ", app.t("contact_labels")), DIM), Span::raw(c.labels.join(", "))])); }
    if let [_, _, ..] = app.cards.data.books.as_slice() && let Some(b) = app.cards.data.books.iter().find(|b| b.url == c.id.book) { lines.push(Line::from(vec![Span::styled(format!("{}: ", app.t("contact_book")), DIM), Span::raw(b.name.clone())])); }
    if !c.note.is_empty() { lines.push(Line::raw("")); lines.extend(c.note.lines().map(Line::raw)); }
    lines
}
