use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::ui::theme;

const LOGO: &[&str] = &[
    r"         _            _ _  ",
    r"  _   _ | |_      ___| (_) ",
    r" | | | || __|____/ __| | | ",
    r" | |_| || ||____| (__| | | ",
    r"  \__, | \__|    \___|_|_| ",
    r"  |___/                    ",
];

pub fn render(frame: &mut Frame, area: Rect, search_history: &[String], selected: usize) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(10),
            Constraint::Length(LOGO.len() as u16 + 1),
            Constraint::Length(2),
            Constraint::Min(5),
        ])
        .split(area);

    let logo_lines: Vec<Line> = LOGO
        .iter()
        .map(|line| {
            Line::from(Span::styled(
                *line,
                Style::default()
                    .fg(theme::ACCENT)
                    .add_modifier(Modifier::BOLD),
            ))
        })
        .collect();
    frame.render_widget(
        Paragraph::new(logo_lines).alignment(Alignment::Center),
        chunks[1],
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "YouTube in your terminal",
            theme::muted(),
        )))
        .alignment(Alignment::Center),
        chunks[2],
    );

    // A centered column: recent searches, then the first keys to know.
    let column_width = 44.min(chunks[3].width);
    let column = Rect::new(
        chunks[3].x + (chunks[3].width - column_width) / 2,
        chunks[3].y + 1,
        column_width,
        chunks[3].height.saturating_sub(1),
    );
    let mut lines: Vec<Line> = Vec::new();
    if !search_history.is_empty() {
        lines.push(Line::from(Span::styled(
            "RECENT SEARCHES",
            Style::default().fg(theme::DIM).add_modifier(Modifier::BOLD),
        )));
        // As many as fit above the key hints (5 lines incl. spacing).
        let fit = (column.height as usize).saturating_sub(7).clamp(1, 8);
        for (i, query) in search_history.iter().take(fit).enumerate() {
            let line = if i == selected {
                Line::from(vec![
                    Span::styled("▌ ", Style::default().fg(theme::ACCENT)),
                    Span::styled(query.as_str(), theme::title()),
                ])
                .style(Style::default().bg(theme::SELECTED_BG))
            } else {
                Line::from(vec![
                    Span::raw("  "),
                    Span::styled(query.as_str(), theme::muted()),
                ])
            };
            lines.push(line);
        }
        lines.push(Line::from(""));
    }
    let key = |k: &str, what: &str| {
        Line::from(vec![
            Span::styled(
                format!("{k:>5}  "),
                Style::default()
                    .fg(theme::TEXT)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(what.to_string(), theme::dim()),
        ])
    };
    lines.push(key("/", "search YouTube"));
    if !search_history.is_empty() {
        lines.push(key("enter", "search again"));
    }
    lines.push(key("tab", "feed, saved, trending"));
    lines.push(key("?", "all keys"));
    frame.render_widget(Paragraph::new(lines), column);
}
