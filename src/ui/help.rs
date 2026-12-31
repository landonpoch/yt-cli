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
            ("e  E", "Add to the queue: at the end / to play next"),
            ("Q", "Show the queue (remove, clear)"),
            ("p", "Switch player (terminal / mpv / vlc)"),
            ("d", "Video details"),
            ("y", "Copy link"),
            ("D", "Download to the current directory (mp4)"),
            ("A", "Download just the sound (mp3)"),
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

/// The mini player's keys, shown while a video plays on.
const MINI_PLAYER: (&str, &[(&str, &str)]) = (
    "Mini player",
    &[
        ("b", "Full size"),
        ("Space  n  N", "Pause, next / previous video"),
        (",  .  -  +", "Back / forward 10 s, volume"),
        ("v  V", "Pixels on / off, hide / show the video"),
        ("m  X", "Mute, stop"),
    ],
);

/// The popup's lines, for a window `rows` tall.
fn lines(rows: u16, playing: bool) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = Vec::new();
    let sections = playing.then_some(&MINI_PLAYER).into_iter().chain(SECTIONS);
    for (i, (section, bindings)) in sections.enumerate() {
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

    if lines.len() + 2 > rows as usize {
        // A short window: leave out the blank lines, to fit more keys.
        lines.retain(|line| line.width() > 0);
    }
    lines
}

/// Where the popup goes.
pub fn popup_area(area: Rect, playing: bool) -> Rect {
    let width = 62.min(area.width);
    let height = (lines(area.height, playing).len() as u16 + 2).min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

pub fn render(frame: &mut Frame, area: Rect, playing: bool) {
    let popup = popup_area(area, playing);
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines(area.height, playing))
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
