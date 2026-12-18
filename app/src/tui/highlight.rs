//! A text in org-mode or Markdown drawn in colour: the pieces of
//! `mince_core::highlight`, each with the colours of its classes.

use mince_core::highlight::{runs, Marks, Run};
use mince_core::Format;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

pub fn render(text: &str, format: Format, marks: &Marks) -> Vec<Line<'static>> {
    coloured(runs(text, format, marks))
}

pub fn coloured(lines: Vec<Vec<Run>>) -> Vec<Line<'static>> {
    lines.into_iter().map(|line| line.into_iter().map(|r| Span::styled(r.text, r.class.split(' ').fold(Style::new(), style))).collect()).collect()
}

/// `s` with the colours of the class `class`.
fn style(s: Style, class: &str) -> Style {
    match class {
        "h1" => s.fg(Color::Red).add_modifier(Modifier::BOLD),
        "h2" => s.fg(Color::Blue).add_modifier(Modifier::BOLD),
        "h3" => s.fg(Color::Yellow),
        "h4" | "tbl" | "link" | "y-key" => s.fg(Color::Cyan),
        "h5" | "md-code" | "y-str" => s.fg(Color::Green),
        "h6" | "ts-date" | "y-num" => s.fg(Color::LightRed),
        "mk" | "h-stars" | "ts-off" => s.add_modifier(Modifier::DIM),
        "kw" | "ts" => s.fg(Color::DarkGray),
        "tags" | "fn" | "ts-day" | "y-word" => s.fg(Color::Magenta),
        "em-b" | "fn-def" => s.add_modifier(Modifier::BOLD),
        "em-i" => s.add_modifier(Modifier::ITALIC),
        "em-u" | "link-t" | "link-d" => s.add_modifier(Modifier::UNDERLINED),
        "em-s" => s.add_modifier(Modifier::CROSSED_OUT),
        "md-quote" | "blk-quote" | "blk-comment" => s.fg(Color::DarkGray).add_modifier(Modifier::ITALIC),
        "region" => s.add_modifier(Modifier::REVERSED),
        "found" => s.fg(Color::Black).bg(Color::Yellow),
        "current" => s.bg(Color::LightRed),
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(line: &Line, text: &str) -> Style { line.spans.iter().find(|s| s.content.contains(text)).unwrap_or_else(|| panic!("{text} not in {line:?}")).style }

    #[test]
    fn colours_of_both_formats() {
        let org = render("* Title\nsome *bold* text\n#+begin_quote\nsaid\n#+end_quote", Format::Org, &Marks::default());
        assert_eq!(styled(&org[0], "Title").fg, Some(Color::Red));
        assert!(styled(&org[1], "bold").add_modifier.contains(Modifier::BOLD));
        assert_eq!(styled(&org[3], "said").fg, Some(Color::DarkGray));
        let md = render("## T\n```\n**x**\n```\n> q", Format::Markdown, &Marks::default());
        assert_eq!(styled(&md[0], "T").fg, Some(Color::Blue));
        assert!(!styled(&md[2], "**x**").add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn marks_over_the_colours() {
        let marks = Marks { found: vec![(0, 2), (6, 8)], current: Some((6, 8)), region: Some((3, 7)), caret: None };
        let lines = render("ab cd\nab", Format::Org, &marks);
        assert_eq!(styled(&lines[0], "ab").bg, Some(Color::Yellow));
        assert!(styled(&lines[0], "cd").add_modifier.contains(Modifier::REVERSED));
        assert_eq!(lines[1].spans[0].style.bg, Some(Color::LightRed));
    }
}
