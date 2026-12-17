//! What is drawn over the screen: the lists, the questions, the settings.

use super::{block, cut, selected, BOLD, DIM, ERROR, HERE};
use crate::tui::input;
use crate::tui::popup::Popup;
use crate::tui::settings::{Form, Over, Panel, Tab};
use crate::tui::state::App;
use mince_core::keybindings::display;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, Paragraph, Tabs, Wrap};
use ratatui::Frame;

/// Before a line typed.
const PROMPT: Span<'static> = Span { style: DIM, content: std::borrow::Cow::Borrowed("› ") };

pub fn draw(f: &mut Frame, app: &App, screen: Rect) {
    let Some(popup) = &app.popup else { return };
    match popup {
        Popup::Choose(c) => {
            let inside = open(f, &c.title, 80, 24);
            let [filter, list] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inside);
            input::draw(f, filter, PROMPT, &c.filter, true);
            let lines = c.found().into_iter().map(|(label, _)| cut(label, list.width as usize));
            f.render_stateful_widget(List::new(lines).highlight_style(HERE), list, &mut selected(c.at));
        }
        Popup::Ask { title, input, .. } => { let inside = open(f, title, 70, 3); input::draw(f, inside, PROMPT, input, true); }
        Popup::Confirm { text, .. } => {
            let inside = open(f, "", 60, 6);
            f.render_widget(Paragraph::new(vec![Line::raw(text.clone()), Line::raw(""), Line::styled(app.t("confirm_keys"), DIM)]).wrap(Wrap { trim: true }), inside);
        }
        Popup::Settings(p) => settings(f, app, p, screen),
    }
}

/// An empty window in the middle of the screen; its inside.
fn open(f: &mut Frame, title: &str, width: u16, height: u16) -> Rect {
    let area = f.area().centered(Constraint::Max(width), Constraint::Max(height));
    let b = block(title.to_string(), true);
    let inside = b.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(b, area);
    inside
}

fn settings(f: &mut Frame, app: &App, p: &Panel, screen: Rect) {
    let b = block(app.t("action_open_settings"), true);
    let inside = b.inner(screen);
    f.render_widget(b, screen);
    let [tabs, list, help] = Layout::vertical([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).areas(inside);
    let names = Tabs::new(Tab::ALL.map(|t| app.t(t.labels().0))).select(Tab::ALL.iter().position(|t| *t == p.tab)).style(DIM).highlight_style(HERE);
    f.render_widget(names, tabs);
    let width = list.width as usize;
    let half = width * 2 / 3;
    let lines = app.panel_lines(p.tab).into_iter().map(|(name, value)| {
        Line::from(vec![Span::raw(format!("{:<half$}", cut(&name, half.saturating_sub(1)))), Span::styled(cut(&value, width - half), BOLD)])
    });
    f.render_stateful_widget(List::new(lines).highlight_style(HERE), list, &mut selected(p.at));
    // What went wrong is told here: the line at the bottom is far from the eyes
    let said = if app.status.1 { Line::styled(app.status.0.clone(), ERROR) } else { Line::styled(app.t(p.tab.labels().1), DIM) };
    f.render_widget(Paragraph::new(said).wrap(Wrap { trim: true }), help);
    match &p.over {
        None => {}
        Some(Over::Account(form)) => account(f, app, form),
        Some(Over::Value(id, input)) => { let inside = open(f, &app.t(&format!("option_{id}")), 70, 3); input::draw(f, inside, PROMPT, input, true); }
        Some(Over::Keys(_, id, keys)) => {
            let inside = open(f, &app.t(&format!("action_{id}")), 70, 5);
            f.render_widget(Paragraph::new(vec![Line::styled(display(&keys.join(" ")), BOLD), Line::raw(""), Line::styled(app.t("press_key"), DIM)]).wrap(Wrap { trim: true }), inside);
        }
    }
}

fn account(f: &mut Frame, app: &App, form: &Form) {
    let inside = open(f, &app.t("settings_accounts"), 84, form.fields.len() as u16 + 4);
    let names: Vec<String> = form.fields.iter().map(|(key, _)| app.t(key)).collect();
    let wide = names.iter().map(|n| n.chars().count()).max().unwrap_or(0) + 2;
    let rows = Layout::vertical(vec![Constraint::Length(1); names.len() + 2]).split(inside);
    for (i, name) in names.iter().enumerate() {
        let label = Span::styled(format!("{name:<wide$}"), if i == form.at { BOLD } else { DIM });
        input::draw(f, rows[i], label, &form.shown(i), i == form.at);
    }
    f.render_widget(if app.status.1 { Line::styled(app.status.0.clone(), ERROR) } else { Line::styled(app.t("form_help"), DIM) }, rows[names.len() + 1]);
}
