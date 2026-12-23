use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

const BINDINGS: &[(&str, &str)] = &[
    ("j / ↓", "Move down"),
    ("k / ↑", "Move up"),
    ("Enter", "Play video / open playlist or channel"),
    ("a", "Play all (playlist/queue from current)"),
    ("d", "Video details"),
    ("c", "Browse channel"),
    ("p", "Cycle player (terminal/mpv/vlc)"),
    ("/ ", "Search"),
    ("l / →", "Next page"),
    ("h / ←", "Previous page"),
    ("Tab", "Next tab"),
    ("Shift+Tab", "Previous tab"),
    ("1-5", "Jump to tab"),
    ("s", "Save / unsave video"),
    ("S", "Follow / unfollow channel"),
    ("y", "Copy URL to clipboard"),
    ("?", "Toggle this help"),
    ("Esc", "Back / close"),
    ("q", "Quit (or back if in channel)"),
    ("Ctrl+c", "Force quit"),
];

pub fn render(frame: &mut Frame, area: Rect) {
    let popup = centered_rect(50, 70, area);

    frame.render_widget(Clear, popup);

    let lines: Vec<Line> = BINDINGS
        .iter()
        .map(|(key, desc)| {
            Line::from(vec![
                Span::styled(
                    format!("{key:>14}"),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("  "),
                Span::styled(*desc, Style::default().fg(Color::White)),
            ])
        })
        .collect();

    let help = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Keybindings ")
            .title_style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .border_style(Style::default().fg(Color::DarkGray)),
    );

    frame.render_widget(help, popup);
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}
