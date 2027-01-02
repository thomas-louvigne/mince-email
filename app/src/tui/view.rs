//! What the terminal interface draws: the columns of frames, the mail read or
//! written, the line at the bottom.

use super::compose::{Compose, FIELDS};
use super::input;
use super::highlight::{coloured, render};
use super::state::{App, Entry, Focus, Source};
use crate::dates;
use mince_core::account::{line, mailboxes, Account};
use mince_core::editor::Mode;
use mince_core::highlight::Marks;
use mince_core::keybindings::{display, Place};
use mince_core::layout::Column;
use mince_core::line::{needs_names, nothing, titled};
use mince_core::folders::{self, nested, Nested};
use mince_core::mail::{join_addresses, size_shown, Attachment, Folder, FolderKind};
use mince_core::Frame as Part;
use mince_core::query::{judged, Verdict};
use mince_core::tags::color;
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Tabs, Wrap};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

mod attachment;
mod contacts;
mod over;

/// Narrower, only the part with the keyboard is shown.
const NARROW: u16 = 90;

/// The colours of `account::LINES`, as the terminal has them.
const LINES: [Color; 6] = [Color::Red, Color::Blue, Color::Yellow, Color::Green, Color::Magenta, Color::Cyan];

/// The colour of a tag, as the terminal has it.
fn tag_color(app: &App, tag: &str) -> Option<Color> {
    Some(match color(&app.settings.tag_colors, tag)? { "red" => Color::Red, "orange" => Color::Indexed(208), "yellow" => Color::Yellow, "green" => Color::Green, "cyan" => Color::Cyan, "blue" => Color::Blue, _ => Color::Magenta })
}

const DIM: Style = Style::new().fg(Color::DarkGray);
const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const ERROR: Style = Style::new().fg(Color::Red);
const CHEERED: Style = Style::new().fg(Color::Green).add_modifier(Modifier::BOLD);
/// The line of the cursor, in the frame with the keyboard.
const HERE: Style = Style::new().add_modifier(Modifier::REVERSED);

pub fn draw(f: &mut Frame, app: &mut App) {
    let [screen, bottom] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(f.area());
    app.areas.clear();
    app.search_bar = Rect::ZERO;
    let bar = u16::from(app.tabs.several());
    let [tabs, screen] = Layout::vertical([Constraint::Length(bar), Constraint::Min(0)]).areas(screen);
    app.tab_bar = tabs;
    if bar > 0 { f.render_widget(Tabs::new(app.tab_names()).select(app.tabs.at()).style(DIM).highlight_style(HERE), tabs); }
    if app.in_settings() {} else if app.in_contacts() { contacts::draw(f, app, screen); } else if screen.width < NARROW { narrow(f, app, screen); } else { wide(f, app, screen); }
    // The name being changed, when its line is not on the screen
    let folders = app.areas.iter().any(|(_, f)| *f == Focus::Folders);
    match &app.renaming {
        Some((_, input)) if !folders || app.renamed_at().is_none() => input::draw_field(f, bottom, Span::styled(format!("{}: ", app.t("folder_new_name")), DIM), input, true),
        _ => status(f, app, bottom),
    }
    over::draw(f, app, screen);
}

fn narrow(f: &mut Frame, app: &mut App, area: Rect) {
    match app.focus {
        Focus::Folders => frame(f, app, Part::Folders, area),
        Focus::Mails => frame(f, app, Part::Mails, area),
        Focus::Thread => frame(f, app, Part::Thread, area),
        Focus::Attachments => {
            let below = if app.look() { Constraint::Fill(1) } else { Constraint::Length(0) };
            let [list, picture] = Layout::vertical([if below == Constraint::Fill(1) { Constraint::Length(height(app, Part::Attachments)) } else { Constraint::Fill(1) }, below]).areas(area);
            frame(f, app, Part::Attachments, list);
            if picture.height > 0 { attachment::draw(f, app, picture); }
        }
        Focus::Reader | Focus::Compose => center(f, app, area),
    }
}

fn wide(f: &mut Frame, app: &mut App, area: Rect) {
    let mut columns = Column::ALL.map(|c| app.settings.layout.shown(c).into_iter().filter(|p| has_content(app, *p)).collect::<Vec<_>>());
    // A tab of its own shows a mail and what goes with it
    let aside = app.tabs.at() > 0;
    if aside { for c in &mut columns { c.retain(|p| matches!(p, Part::Thread | Part::Attachments)); } }
    // In two columns, the list and the mail take turns at the same place
    let list = columns.iter().position(|c| c.contains(&Part::Mails)).filter(|_| !app.settings.beside);
    let busy = app.reading.is_some() || app.writing_here();
    if busy && list.is_some() { for c in &mut columns { c.retain(|p| *p != Part::Mails); } }
    let list = list.filter(|_| !busy);
    let width = |i: usize| if list == Some(i) { Constraint::Fill(1) } else if columns[i].is_empty() { Constraint::Length(0) } else { Constraint::Percentage(app.settings.widths[i]) };
    let [left, middle, mail, right] = Layout::horizontal([width(0), width(1), if list.is_some() { Constraint::Length(0) } else { Constraint::Fill(1) }, width(2)]).areas(area);
    for (parts, area) in columns.iter().zip([left, middle, right]) {
        let heights = parts.iter().map(|p| if p.grows() { Constraint::Fill(1) } else { Constraint::Length(height(app, *p)) });
        for (part, area) in parts.iter().zip(Layout::vertical(heights).split(area).iter()) { frame(f, app, *part, *area); }
    }
    if list.is_none() { center(f, app, mail); }
}

/// A frame with nothing to show leaves its place to the others.
fn has_content(app: &App, part: Part) -> bool {
    match part {
        Part::Thread => app.reading.as_ref().is_some_and(|r| r.thread.len() > 1),
        Part::Attachments => app.reading.as_ref().is_some_and(|r| !r.mail.attachments.is_empty()),
        _ => true,
    }
}

fn height(app: &App, part: Part) -> u16 {
    let lines = match part {
        Part::Actions => ACTIONS.len(),
        Part::Attachments => app.reading.as_ref().map_or(0, |r| r.mail.attachments.len().min(8)),
        Part::Shortcuts => SHORTCUTS.len(),
        _ => 0,
    };
    lines as u16 + 2
}

/// The actions the frames name with their shortcuts.
const ACTIONS: [&str; 5] = ["compose", "sync", "open_contacts", "open_settings", "quit"];
const SHORTCUTS: [&str; 8] = ["reply", "reply_all", "forward", "archive", "delete_mail", "search", "command_list", "show_shortcuts"];

fn block<'a>(title: String, focused: bool) -> Block<'a> {
    let style = if focused { Style::new().fg(Color::Cyan) } else { DIM };
    Block::bordered().border_type(BorderType::Rounded).border_style(style).title(Span::styled(format!(" {title} "), if focused { BOLD } else { Style::new() }))
}

fn frame(f: &mut Frame, app: &mut App, part: Part, area: Rect) {
    let focus = match part { Part::Folders => Some(Focus::Folders), Part::Mails => Some(Focus::Mails), Part::Thread => Some(Focus::Thread), Part::Attachments => Some(Focus::Attachments), _ => None };
    let focused = focus == Some(app.focus);
    let title = match (part, &app.source) {
        (Part::Mails, Source::Search(q)) => app.texts.with("search_results", &[("query", q)]),
        (Part::Mails, Source::Inboxes) => app.t("all_inboxes"),
        (Part::Mails, Source::Starred) => app.t("starred"),
        (Part::Mails, Source::Drafts) => app.t("drafts"),
        (Part::Mails, Source::Folder { account, name }) => titled(&app.folders().find(|f| f.account == *account && f.name == *name).map_or(name.clone(), |f| app.folder_title(f)), account, &app.engine.accounts()),
        _ => app.t(part.label()),
    };
    let title = if part == Part::Mails && !app.picked.is_empty() { format!("{title} · {}", app.texts.with("selected_count", &[("count", &app.picked.len().to_string())])) } else { title };
    let mut b = block(title, focused);
    if part == Part::Mails && app.lines() > 0 && let Some(a) = app.emptied_by() { b = b.title_bottom(format!(" {} ", app.with_shortcut(a.id()))); }
    let inside = b.inner(area);
    f.render_widget(b, area);
    let inside = if part == Part::Mails { search_line(f, app, inside) } else { inside };
    if let Some(focus) = focus { app.areas.push((inside, focus)); }
    let width = inside.width as usize;
    let here = if focused { HERE } else { BOLD };
    match part {
        Part::Folders => {
            let all: Vec<Folder> = app.folders().cloned().collect();
            let mut places = nested(&all);
            for n in &mut places { n.name = folders::title(&all, &n.folder, &n.name, |k| app.t(k)); }
            let lines: Vec<Line> = app.entries.iter().map(|e| entry(app, e, &places, width)).collect();
            let under = app.held.as_ref().and_then(|h| h.over);
            let renamed = app.renamed_at();
            app.folder_list.select(Some(under.or(renamed).unwrap_or(app.entry_at)));
            f.render_stateful_widget(List::new(lines).highlight_style(if under.is_some() { HERE } else { here }), inside, &mut app.folder_list);
            if let (Some(at), Some((folder, input))) = (renamed, &app.renaming) {
                let row = Rect { y: inside.y + (at - app.folder_list.offset()) as u16, height: 1, ..inside }.intersection(inside);
                let depth = places.iter().find(|n| n.folder.name == folder.name && n.folder.account == folder.account).map_or(0, |n| n.depth);
                f.render_widget(Clear, row);
                input::draw_field(f, row, Span::raw("  ".repeat(depth + 1)), input, true);
            }
        }
        Part::Mails => {
            let Some(items) = mails(app, width) else {
                let empty = if app.engine.accounts().is_empty() { app.t("no_account") } else { nothing(&app.texts, &app.phrases, app.luck, &app.source, &app.folders().cloned().collect::<Vec<_>>()) };
                return f.render_widget(Paragraph::new(empty).style(DIM).wrap(Wrap { trim: true }), inside);
            };
            app.mail_list.select(Some(app.row_at));
            if items.len() * 2 > inside.height as usize { bar(f, area, items.len(), app.row_at); }
            f.render_stateful_widget(List::new(items).highlight_style(if focused { HERE } else { Style::new().bg(Color::Indexed(238)) }), inside, &mut app.mail_list);
        }
        Part::Thread => if let Some(r) = &app.reading {
            let lines = r.thread.iter().map(|e| cut(&format!("{} {}", dates::short(e.date), e.from.shown()), width));
            f.render_stateful_widget(List::new(lines).highlight_style(here), inside, &mut selected(r.thread_at));
        },
        Part::Attachments => if let Some(r) = &app.reading {
            let kept = |a: &Attachment| if app.saved.contains_key(&(r.mail.envelope.id.clone(), a.index)) { "✓ " } else { "" };
            let lines = r.mail.attachments.iter().map(|a| cut(&format!("{}{} ({})", kept(a), a.name, size_shown(a.size)), width));
            f.render_stateful_widget(List::new(lines).highlight_style(if focused { HERE } else { Style::new() }), inside, &mut selected(r.attachment_at));
        },
        Part::Actions | Part::Shortcuts => {
            let ids: &[&str] = if part == Part::Actions { &ACTIONS } else { &SHORTCUTS };
            f.render_widget(List::new(ids.iter().map(|id| if app.lacks_account(id) { shortcut(app, id).patch_style(DIM) } else { shortcut(app, id) })), inside);
        }
    }
}

/// What is said of a search while it is typed.
fn verdict(app: &App, said: Verdict) -> Line<'static> {
    match said {
        Ok(key) => Line::styled(format!("✓ {}", app.t(key)), CHEERED),
        Err((key, detail)) => Line::styled(format!("✗ {}", app.texts.with(key, &[("detail", &detail)])), ERROR),
    }
}

/// The field of the search at the top of the list, with its filters while it is typed; what is left.
fn search_line(f: &mut Frame, app: &mut App, area: Rect) -> Rect {
    let help: Vec<Line> = app.finding.as_ref().map(|i| judged(i.value()).map(|v| verdict(app, v)).into_iter().chain([Line::styled(app.t("search_help"), DIM)]).collect()).unwrap_or_default();
    let lines = help.iter().map(|l| l.width().div_ceil(area.width.max(1) as usize) + 1).sum::<usize>().min(8) as u16;
    let [line, below, left] = Layout::vertical([Constraint::Length(1), Constraint::Length(lines), Constraint::Min(1)]).areas(area);
    let sign = Span::styled("⌕ ", Style::new().fg(Color::Cyan));
    match &app.finding {
        Some(input) => input::draw_field(f, line, sign, input, true),
        None if app.searched().is_empty() => {
            let key = app.kb.of("search").first().map(|k| display(k)).unwrap_or_default();
            f.render_widget(Line::from(vec![sign, Span::styled(format!("{} ({key})", app.t("search_prompt")), DIM)]), line);
        }
        None => f.render_widget(Line::from(vec![sign, Span::raw(app.searched().to_string())]), line),
    }
    f.render_widget(Paragraph::new(help).wrap(Wrap { trim: true }), below);
    app.search_bar = line;
    left
}

/// A list whose cursor is on the line `at`.
fn selected(at: usize) -> ListState { ListState::default().with_selected(Some(at)) }

/// The place in what is longer than its frame, on the right edge.
fn bar(f: &mut Frame, area: Rect, length: usize, at: usize) {
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight).begin_symbol(None).end_symbol(None).track_symbol(None).style(DIM);
    f.render_stateful_widget(bar, area.inner(Margin::new(0, 1)), &mut ScrollbarState::new(length).position(at));
}

fn shortcut(app: &App, id: &str) -> Line<'static> {
    let key = app.kb.of(id).first().map(|k| display(k)).unwrap_or_default();
    Line::from(vec![Span::styled(format!("{key} "), Style::new().fg(Color::Cyan)), Span::raw(app.t(&format!("action_{id}")))])
}

fn entry(app: &App, e: &Entry, places: &[Nested], width: usize) -> Line<'static> {
    match e {
        Entry::Inboxes => Line::raw(format!("≡ {}", app.t("all_inboxes"))),
        Entry::Starred => Line::raw(format!("★ {}", app.t("starred"))),
        Entry::Drafts => Line::raw(format!("✎ {}", app.t("drafts"))),
        Entry::Account(name) => {
            let color = LINES[line(&app.engine.accounts(), name)];
            let (sign, style) = if app.syncing.contains(name) { (" ⟳", BOLD.fg(color)) } else if app.failing.contains(name) { (" !", ERROR) } else { ("", BOLD) };
            Line::from(vec![Span::styled("◉ ", color), Span::styled(cut(name, width.saturating_sub(4)), BOLD.fg(color)), Span::styled(sign, style)])
        }
        Entry::Folder(f) => {
            let (depth, name) = places.iter().find(|n| n.folder == *f).map_or((0, f.label.as_str()), |n| (n.depth, n.name.as_str()));
            let color = f.tag().and_then(|t| tag_color(app, t));
            // The sign of the tags in the list, around the name in line with the others
            let name = match color { Some(c) => Span::styled(format!(" [{name}]"), c), None => Span::raw(format!("  {name}")) };
            let unread = if f.unread > 0 { format!(" ({})", f.unread) } else { String::new() };
            shorten(Line::from(vec![Span::raw("  ".repeat(depth)), name, Span::raw(unread)]), width).style(if f.unread > 0 { BOLD } else { Style::new() })
        }
    }
}

/// The accounts as the lines of a map, each mail a station of its own; a line at
/// most by colour.
struct Map { tracks: Vec<usize>, accounts: Vec<Account> }

impl Map {
    fn of(app: &App) -> Self {
        let accounts = app.engine.accounts();
        let tracks = match &app.source {
            Source::Folder { account, .. } => vec![line(&accounts, account)],
            Source::Drafts => vec![],
            _ => mailboxes(&accounts).map(|a| line(&accounts, &a.name)).collect::<std::collections::BTreeSet<_>>().into_iter().collect(),
        };
        Self { tracks, accounts }
    }

    /// The tracks beside the first line of a mail of `account`, and beside the second.
    fn beside(&self, account: &str, unread: bool, picked: bool) -> [Vec<Span<'static>>; 2] {
        let here = line(&self.accounts, account);
        let track = |sign: &'static str| self.tracks.iter().map(|&t| Span::styled(if t == here { sign } else { "│" }, LINES[t])).chain([Span::raw(" ")]).collect();
        [track(if picked { "✓" } else if unread { "●" } else { "○" }), track("│")]
    }
}

/// The column of the triangle that unfolds a conversation, in the list.
pub fn fold_at(app: &App) -> usize { Map::of(app).tracks.len() + 1 }

/// The list, two lines for each mail; none when it is empty.
fn mails(app: &App, width: usize) -> Option<Vec<ListItem<'static>>> {
    if app.lines() == 0 { return None; }
    let map = Map::of(app);
    let width = width.saturating_sub(map.tracks.len() + 1);
    let item = |first: String, tags: Vec<Span<'static>>, right: String, second: Line<'static>, bold: bool, [mut a, mut b]: [Vec<Span<'static>>; 2]| {
        // The tags leave half of the line to the name
        let tags = shorten(Line::from(tags), width / 2);
        let taken = tags.width() + right.width();
        let first = cut(&first, width.saturating_sub(taken + 1));
        let (gap, style) = (width.saturating_sub(first.width() + taken), if bold { BOLD } else { Style::new() });
        a.push(Span::styled(format!("{first}{}", " ".repeat(gap)), style));
        a.extend(tags.spans);
        a.push(Span::styled(right, style));
        b.extend(shorten(second, width).spans);
        ListItem::new(vec![Line::from(a), Line::from(b)])
    };
    if app.source == Source::Drafts {
        return Some(app.drafts.iter().map(|d| item(format!("✎ {}", d.draft.to), vec![], String::new(), Line::raw(format!("  {}", d.draft.subject)), false, Default::default())).collect());
    }
    let names = needs_names(&map.accounts);
    Some(app.rows.iter().enumerate().map(|(i, r)| {
        let e = &app.mails[r.mail];
        let open = app.rows.get(i + 1).is_some_and(|next| next.count == 0);
        let indent = if r.count == 0 { "   " } else { "" };
        let fold = match r.count { 0 | 1 => "", _ if open => "▾ ", _ => "▸ " };
        let count = if r.count > 1 { format!(" ({})", r.count) } else { String::new() };
        let marks = [(r.starred, "★"), (e.flags.answered, "↩")].iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect::<String>();
        let first = format!("{indent}{fold}{marks}{}{}{count}", if marks.is_empty() { "" } else { " " }, e.from.shown());
        let subject = format!("{indent}{}{}", if e.has_attachments { "⎘ " } else { "" }, e.subject);
        // Past the colours there are, the account is named
        let named = (names && app.source.is_shared()).then(|| Span::styled(format!("{} ", e.id.account), DIM));
        let tags = named.into_iter().chain(e.tags.iter().map(|t| Span::styled(format!("[{t}] "), tag_color(app, t).unwrap_or(Color::Cyan)))).collect();
        let second = Line::from_iter(std::iter::once(Span::styled(subject, if r.unread { BOLD } else { Style::new() })).chain([Span::styled(format!("  {}", e.extract), DIM)]));
        item(first, tags, dates::short(e.date), second, r.unread, map.beside(&e.id.account, r.unread, app.picked.contains(&e.id)))
    }).collect())
}

/// The mail written, else the one read.
fn center(f: &mut Frame, app: &mut App, area: Rect) {
    if app.writing_here() { return compose(f, app, area); }
    if app.look() { return attachment::draw(f, app, area); }
    let focused = app.focus == Focus::Reader;
    let colors: Vec<Option<Color>> = app.reading.iter().flat_map(|r| &r.mail.envelope.tags).map(|t| tag_color(app, t)).collect();
    let Some(r) = &mut app.reading else {
        f.render_widget(Paragraph::new(Line::styled(app.texts.get("no_mail_open").to_string(), DIM)).centered().block(block("Mince Email".into(), focused)), area);
        return;
    };
    let e = &r.mail.envelope;
    let mut b = block(e.subject.clone(), focused);
    // In the place of the list
    if app.tabs.at() == 0 && !app.settings.beside { b = b.title_bottom(format!(" {}: {} ", display("Escape"), app.texts.get("back_to_list"))); }
    let inside = b.inner(area);
    f.render_widget(b, area);
    let field = |key: &str, value: String| Line::from(vec![Span::styled(format!("{}: ", app.texts.get(key)), DIM), Span::raw(value)]);
    let mut lines = vec![field("field_from", e.from.to_string()), field("field_to", join_addresses(&e.to))];
    if !e.cc.is_empty() { lines.push(field("field_cc", join_addresses(&e.cc))); }
    if !e.tags.is_empty() { lines.push(Line::from_iter(std::iter::once(Span::styled(format!("{}: ", app.texts.get("tags")), DIM)).chain(e.tags.iter().zip(&colors).enumerate().flat_map(|(i, (t, c))| [Span::raw(if i > 0 { ", " } else { "" }), Span::styled(t.clone(), c.unwrap_or_default())])))); }
    if app.entries.iter().any(|f| matches!(f, Entry::Folder(f) if f.kind == FolderKind::Junk && f.account == e.id.account && f.name == e.id.folder)) {
        let key = app.kb.of("not_spam").first().map(|k| display(k)).unwrap_or_default();
        lines.push(Line::styled(format!("{} {key}: {}", app.texts.get("in_spam"), app.texts.get("action_not_spam")), Style::new().fg(Color::Yellow)));
    }
    if r.mail.doubtful { lines.push(Line::styled(app.texts.get("sender_doubtful").to_string(), Style::new().fg(Color::Red))); }
    lines.extend([field("field_date", dates::long(e.date)), Line::raw("")]);
    lines.extend(render(&clean(&r.mail.text), r.format, &Marks::default()));
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    // Not past the end
    let last = text.line_count(inside.width).saturating_sub(inside.height as usize);
    r.scroll = r.scroll.min(last.min(u16::MAX as usize) as u16);
    if last > 0 { bar(f, area, last, r.scroll as usize); }
    f.render_widget(text.scroll((r.scroll, 0)), inside);
    app.areas.push((inside, Focus::Reader));
}

/// A text of a stranger without what could command the terminal.
fn clean(text: &str) -> String { text.replace('\t', "    ").chars().filter(|c| *c == '\n' || !c.is_control()).collect() }

/// The lines over the text of a mail written: its fields, the bar, its attachments, a rule.
pub fn compose_head(c: &Compose) -> usize { if c.config.is_some() { 0 } else { c.rows().len() + c.draft.attachments.len() + 2 } }

fn compose(f: &mut Frame, app: &mut App, area: Rect) {
    app.draw_pictures();
    let focused = app.focus == Focus::Compose;
    let (texts, popup) = (&app.texts, app.popup.is_some());
    let Some(c) = &mut app.compose else { return };
    let form = texts.get(if c.draft.html { "as_html" } else { "as_text" });
    let mode = match c.editor.vi_mode() {
        Some(Mode::Normal) => texts.get("mode_normal"), Some(Mode::Insert) => texts.get("mode_insert"),
        Some(_) => texts.get("mode_visual"), None => "",
    };
    let title = if c.config.is_some() { c.draft.subject.clone() } else { format!("{} · {} · {form}", c.draft.account, c.draft.format.id()) };
    let b = block(title, focused).title_bottom(mode);
    let inside = b.inner(area);
    f.render_widget(b, area);
    let head_height = compose_head(c).min(inside.height as usize) as u16;
    let [head, text] = Layout::vertical([Constraint::Length(head_height), Constraint::Min(0)]).areas(inside);
    let has_keys = focused && !popup;
    let rows = c.rows();
    for (y, &n) in rows.iter().enumerate().take(head.height as usize) {
        let (row, label) = (Rect { y: head.y + y as u16, height: 1, ..head }, Span::styled(format!("{}: ", texts.get(FIELDS[n])), DIM));
        input::draw_field(f, row, label, &c.fields[n], has_keys && c.field == Some(n));
    }
    let mut lines: Vec<Line> = vec![Line::styled(c.bar(texts).iter().map(|(name, ..)| name.as_str()).collect::<Vec<_>>().join(" "), Style::new().fg(Color::Cyan))];
    lines.extend(c.draft.attachments.iter().map(|a| Line::styled(format!("⎘ {a}"), Style::new().fg(Color::Cyan))));
    lines.push(Line::styled("─".repeat(head.width as usize), DIM));
    let under = rows.len().min(head.height as usize) as u16;
    f.render_widget(Paragraph::new(lines), Rect { y: head.y + under, height: head.height - under, ..head });

    let gutter = c.editor.gutter();
    let width = (text.width as usize).saturating_sub(gutter + 1);
    c.height = text.height as usize;
    c.editor.follow_cursor(c.height, width);
    let shown = c.editor.lines_shown();
    let pictures = c.editor.pictures(&c.draft.attachments).into_iter().zip(&shown).filter(|(_, (hidden, _))| !hidden);
    c.pictures.lie(pictures.map(|(all, _)| all.into_iter().map(|i| c.draft.attachments[i].clone()).collect()).collect());
    c.editor.top = c.pictures.top(c.editor.top, c.editor.row(), c.height);
    let marks = Marks { found: c.editor.matches(), current: c.editor.search.as_ref().and_then(|s| s.current), region: c.editor.vi_selected().or(c.editor.region()), caret: None };
    let body: Vec<Line> = coloured(c.editor.runs(&marks)).into_iter().zip(&shown).enumerate().filter(|(_, (_, (hidden, _)))| !hidden).skip(c.editor.top).take(c.height)
        .map(|(n, (line, (_, folded)))| {
            let mut line = shift(line, c.editor.left);
            if *folded { line.push_span(Span::styled(" …", DIM)); }
            if gutter > 0 { line.spans.insert(0, Span::styled(format!("{:>1$} ", n + 1, gutter - 1), DIM)); }
            line
        }).collect();
    for (row, line) in (c.editor.top..).zip(body) {
        let y = c.pictures.below(c.editor.top, row);
        if y >= c.height { break; }
        let here = Rect { y: text.y + y as u16, height: text.height - y as u16, ..text };
        f.render_widget(line, Rect { height: 1, ..here });
        c.pictures.draw(f, row, here, texts.get("no_preview"), DIM);
    }
    if has_keys && c.field.is_none() {
        f.set_cursor_position(Position::new(text.x + (gutter + c.editor.screen_col() - c.editor.left) as u16, text.y + c.pictures.below(c.editor.top, c.editor.row()) as u16));
    }
    if has_keys { c.draw_names(f, inside); }
    app.areas.push((inside, Focus::Compose));
}

/// The line without its first `n` columns.
pub fn shift(line: Line<'static>, mut n: usize) -> Line<'static> {
    let spans = line.spans.into_iter().filter_map(|s| {
        let kept: String = s.content.chars().skip_while(|c| { let w = c.width().unwrap_or(0); let skip = n > 0; n = n.saturating_sub(w); skip }).collect();
        (!kept.is_empty()).then(|| Span::styled(kept, s.style))
    });
    Line::from(spans.collect::<Vec<_>>())
}

/// The line in `width` columns at most.
fn shorten(line: Line<'static>, mut width: usize) -> Line<'static> {
    let spans: Vec<Span> = line.spans.into_iter().map_while(|s| {
        if width == 0 { return None; }
        let kept = cut(&s.content, width);
        width -= kept.width().min(width);
        Some(Span::styled(kept, s.style))
    }).collect();
    Line::from(spans)
}

/// `s` in `width` columns at most.
pub fn cut(s: &str, width: usize) -> String {
    if s.width() <= width { return s.into(); }
    let mut left = width.saturating_sub(1);
    let kept: String = s.chars().take_while(|c| { let w = c.width().unwrap_or(0); let fits = w <= left; left = left.saturating_sub(w); fits }).collect();
    format!("{kept}…")
}

fn status(f: &mut Frame, app: &App, area: Rect) {
    let search = app.compose.as_ref().and_then(|c| c.editor.search.as_ref()).map(|s| format!("{}: {}", app.t("action_find"), s.query));
    let line = if let Some(s) = search { Line::raw(s) }
        else if !app.status.0.is_empty() { Line::styled(app.status.0.clone(), if app.status.1 { ERROR } else if app.status.0 == app.cheered { CHEERED } else { Style::new() }) }
        else if !app.syncing.is_empty() { Line::styled(app.t("syncing"), DIM) }
        else {
            let places = Place::TOGETHER[if app.in_contacts() { 3 } else { usize::from(app.writing_here()) }];
            let hints = ["show_shortcuts", "command_list", "quit"].iter().filter(|id| places.iter().any(|p| app.kb.tables.table(*p).contains_key(**id)));
            Line::styled(hints.map(|id| format!("{} {}", app.kb.of(id).first().map(|k| display(k)).unwrap_or_default(), app.t(&format!("action_{id}")))).collect::<Vec<_>>().join("  ·  "), DIM)
        };
    f.render_widget(line, area);
}
