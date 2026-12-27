use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use crate::ui::theme;

/// Every key, by what it's for.
const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "Browse",
        &[
            ("j k  ↓ ↑", "Move"),
            ("h l  ← →", "Previous / next page"),
            ("Tab  Shift+Tab", "Next / previous tab"),
            ("1 … 5", "Jump to a tab"),
            ("/", "Search (end with :playlists, :long, :hd)"),
            ("Esc", "Back / close"),
            ("Mouse", "Click select, double-click play, wheel move"),
        ],
    ),
    (
        "Watch",
        &[
            ("Enter", "Play (the list plays on) / open"),
            ("a", "Play all from here"),
            ("p", "Switch player (terminal / mpv / vlc)"),
            ("d", "Video details"),
            ("y", "Copy link"),
        ],
    ),
    (
        "Library",
        &[
            ("s", "Save / unsave video or playlist"),
            ("S", "Follow channel / save open playlist"),
            ("c", "Open channel"),
        ],
    ),
    (
        "App",
        &[
            ("?", "This help"),
            ("q", "Quit (or back from a channel)"),
            ("Ctrl+c", "Quit now"),
        ],
    ),
];

pub fn render(frame: &mut Frame, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();
    for (i, (section, bindings)) in SECTIONS.iter().enumerate() {
        if i > 0 {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(
            format!("  {}", section.to_uppercase()),
            Style::default().fg(theme::DIM).add_modifier(Modifier::BOLD),
        )));
        for (key, desc) in bindings.iter() {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{key:>16}"),
                    Style::default()
                        .fg(theme::TEXT)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("   "),
                Span::styled(*desc, theme::muted()),
            ]));
        }
    }

    let width = 62.min(area.width);
    let height = (lines.len() as u16 + 2).min(area.height);
    let popup = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(theme::SURFACE))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(theme::faint())
                    .style(Style::default().bg(theme::SURFACE))
                    .title(Span::styled(" Keys ", theme::title()))
                    .title_bottom(
                        Line::from(Span::styled(" any key to close ", theme::dim()))
                            .right_aligned(),
                    ),
            ),
        popup,
    );
}
