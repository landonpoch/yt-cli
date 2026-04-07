use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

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
            Constraint::Percentage(20),
            Constraint::Length(LOGO.len() as u16 + 2),
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Percentage(15),
        ])
        .split(area);

    // Logo
    let logo_lines: Vec<Line> = LOGO
        .iter()
        .map(|line| {
            Line::from(Span::styled(
                *line,
                Style::default()
                    .fg(Color::Red)
                    .add_modifier(Modifier::BOLD),
            ))
        })
        .collect();
    frame.render_widget(
        Paragraph::new(logo_lines).alignment(Alignment::Center),
        chunks[1],
    );

    // Tagline
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "Browse YouTube from the terminal",
            Style::default().fg(Color::DarkGray),
        )))
        .alignment(Alignment::Center),
        chunks[2],
    );

    // Content
    let mut lines: Vec<Line> = Vec::new();

    if !search_history.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Recent searches:  (j/k to select, Enter to search)",
            Style::default().fg(Color::Gray),
        )));
        lines.push(Line::from(""));

        for (i, query) in search_history.iter().take(8).enumerate() {
            let is_selected = i == selected;
            if is_selected {
                lines.push(Line::from(vec![
                    Span::styled(
                        "  ▶ ",
                        Style::default().fg(Color::Red),
                    ),
                    Span::styled(
                        query.as_str(),
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]));
            } else {
                lines.push(Line::from(vec![
                    Span::styled(
                        "    ",
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(query.as_str(), Style::default().fg(Color::DarkGray)),
                ]));
            }
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            "  /",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  Search YouTube", Style::default().fg(Color::Gray)),
    ]));
    lines.push(Line::from(vec![
        Span::styled(
            "  Tab",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  Switch tabs", Style::default().fg(Color::Gray)),
    ]));
    lines.push(Line::from(vec![
        Span::styled(
            "  ?",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  All keybindings", Style::default().fg(Color::Gray)),
    ]));

    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center),
        chunks[3],
    );
}
