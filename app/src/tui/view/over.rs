//! What is drawn over the screen: the lists, the questions, the settings.

use super::{block, cut, selected, BOLD, DIM, ERROR, HERE};
use crate::tui::input::{self, Input};
use crate::tui::popup::Popup;
use crate::tui::settings::{Form, INBOX, Over, Panel, Tab};
use crate::tui::state::App;
use mince_core::keybindings::display;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, Paragraph, Tabs, Wrap};
use ratatui::Frame;

/// The choice of no folder, among the folders.
const ALONE: Style = Style::new().fg(Color::Yellow);

/// Before a line typed.
pub const PROMPT: Span<'static> = Span { style: DIM, content: std::borrow::Cow::Borrowed("› ") };

pub fn draw(f: &mut Frame, app: &App, screen: Rect) {
    let Some(popup) = &app.popup else { return };
    match popup {
        Popup::Choose(c) => {
            let inside = open(f, &c.title, 80, 24);
            let [filter, list] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inside);
            input::draw(f, filter, PROMPT, &c.filter, true);
            let lines = c.found().into_iter().map(|(label, _)| Line::styled(cut(&label, list.width as usize), if c.alone.as_ref() == Some(&label) { ALONE } else { Style::new() }));
            f.render_stateful_widget(List::new(lines).highlight_style(HERE), list, &mut selected(c.at));
        }
        Popup::Ask { title, input, .. } => { let inside = open(f, title, 70, 3); input::draw(f, inside, PROMPT, input, true); }
        Popup::Confirm { text, .. } => {
            let inside = open(f, "", 60, 6);
            f.render_widget(Paragraph::new(vec![Line::raw(text.clone()), Line::raw(""), Line::styled(app.t("confirm_keys"), DIM)]).wrap(Wrap { trim: true }), inside);
        }
        Popup::Settings(p) => settings(f, app, p, screen),
        Popup::Contacts => {}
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
    if let Some(Over::Rule(it)) = &p.over {
        let (said, help) = it.judged(&app.texts).unwrap_or((None, "rule_when_help"));
        let about = [app.t(help), app.t("rule_when_help"), app.t("rule_form_help")].into_iter().skip(usize::from(help == "rule_when_help")).map(|t| Line::styled(t, DIM));
        let fields = app.rule_fields(it);
        let [list, below] = Layout::vertical([Constraint::Length(fields.len() as u16 + 1), Constraint::Min(0)]).areas(list);
        fill(f, list, &fields, it.fields.at);
        let wrong = app.status.1.then(|| Line::styled(app.status.0.clone(), ERROR));
        return f.render_widget(Paragraph::new(wrong.into_iter().chain(said.map(|v| super::verdict(app, v))).chain(about).collect::<Vec<_>>()).wrap(Wrap { trim: true }), below);
    }
    let width = list.width as usize;
    let half = width * 2 / 3;
    let lines = app.panel_lines(p.tab).into_iter().map(|(name, value)| {
        Line::from(vec![Span::raw(format!("{:<half$}", cut(&name, half.saturating_sub(1)))), Span::styled(cut(&value, width - half), BOLD)])
    });
    f.render_stateful_widget(List::new(lines).highlight_style(HERE), list, &mut selected(p.at));
    // What went wrong is told here: the line at the bottom is far from the eyes
    let wrong = if app.status.1 { Some(app.status.0.clone()) } else if p.tab == Tab::Rules { app.rules_wrong() } else { None };
    let said = match (&p.over, wrong) {
        (Some(Over::RuleGone(_, asked)), _) => Line::styled(asked.clone(), ALONE),
        (_, Some(wrong)) => Line::styled(wrong, ERROR),
        _ => Line::styled(app.t(p.tab.labels().1), DIM),
    };
    f.render_widget(Paragraph::new(said).wrap(Wrap { trim: true }), help);
    match &p.over {
        // In the tab itself
        None | Some(Over::Rule(_) | Over::RuleGone(..)) => {}
        Some(Over::Account(form)) => account(f, app, form, p),
        Some(Over::Contacts(it)) => {
            let fields: Vec<_> = it.fields.list.iter().enumerate().map(|(i, (key, _))| (app.t(key), if p.seen { it.fields.list[i].1.clone() } else { it.fields.shown(i) })).collect();
            form(f, app, &app.t("action_contact_server"), &fields, it.fields.at, &app.t("contacts_help"), connections(app, p));
        }
        Some(Over::Signature(it)) => {
            let fields: Vec<_> = it.fields.list.iter().map(|(key, value)| (app.t(key), value.clone())).collect();
            form(f, app, &app.t("signature"), &fields, it.fields.at, &app.t("signature_help"), vec![]);
        }
        Some(Over::Value(id, input)) => { let inside = open(f, &app.t(&format!("option_{id}")), 70, 3); input::draw(f, inside, PROMPT, input, true); }
        Some(Over::Keys(_, id, _, keys)) => {
            let inside = open(f, &app.t(&format!("action_{id}")), 70, 5);
            f.render_widget(Paragraph::new(vec![Line::styled(display(&keys.join(" ")), BOLD), Line::raw(""), Line::styled(app.t("press_key"), DIM)]).wrap(Wrap { trim: true }), inside);
        }
    }
}

/// Lines to fill, with the cursor on `at`; what went wrong, else `help`, under them.
pub fn form(f: &mut Frame, app: &App, title: &str, fields: &[(String, Input)], at: usize, help: &str, more: Vec<Line>) -> (u16, u16) {
    let said = if app.status.1 { Line::styled(app.status.0.clone(), ERROR) } else { Line::styled(help.to_string(), DIM) };
    let said: Vec<Line> = std::iter::once(said).chain(more).collect();
    let help = said.iter().map(|l| l.width().div_ceil(76) as u16).sum::<u16>();
    let inside = open(f, title, 84, fields.len() as u16 + 3 + help);
    let [lines, below] = Layout::vertical([Constraint::Min(4), Constraint::Length(help)]).areas(inside);
    f.render_widget(Paragraph::new(said).wrap(Wrap { trim: true }), below);
    fill(f, lines, fields, at)
}

/// The lines themselves; where the value of the one of the cursor is.
fn fill(f: &mut Frame, lines: Rect, fields: &[(String, Input)], at: usize) -> (u16, u16) {
    let wide = fields.iter().map(|(n, _)| n.chars().count()).max().unwrap_or(0) + 2;
    // On a small screen, those around the cursor
    let top = (at + 1).saturating_sub(usize::from(lines.height.saturating_sub(1).max(1)));
    for ((i, (name, input)), row) in fields.iter().enumerate().skip(top).zip(lines.rows()) {
        input::draw(f, row, Span::styled(format!("{name:<wide$}"), if i == at { BOLD } else { DIM }), input, i == at);
    }
    (lines.x + wide as u16, lines.y + (at - top) as u16)
}

/// The keys of the forms of the servers, then what the servers tried said.
fn connections(app: &App, p: &Panel) -> Vec<Line<'static>> {
    let said = p.tried.iter().map(|(name, said)| match said {
        None => Line::raw(format!("… {name}  {}", app.t("account_checking"))),
        Some(Ok(())) => Line::styled(format!("✓ {name}  {}", app.t("connection_works")), Color::Green),
        Some(Err(e)) => Line::styled(format!("✗ {name}  {e}"), Color::Red),
    });
    std::iter::once(Line::styled(app.t("connection_help"), DIM)).chain(said).collect()
}

fn account(f: &mut Frame, app: &App, it: &Form, p: &Panel) {
    let fields: Vec<_> = it.fields.iter().enumerate().map(|(i, (key, value))| (app.t(key), if *key == INBOX && value.value().is_empty() { Input::from(app.t("account_own_inbox").as_str()) } else if p.seen { value.clone() } else { it.shown(i) })).collect();
    form(f, app, &app.t("settings_accounts"), &fields, it.at, &app.t("form_help"), connections(app, p));
}
