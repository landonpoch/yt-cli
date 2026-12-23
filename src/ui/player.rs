//! The now-playing screen: the video, with a header and transport controls
//! around it. The video itself is drawn by tplay straight to the terminal;
//! this only draws what surrounds it, and leaves the video's cells alone.

use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};
use tplay::State;

use crate::app::App;
use crate::playback::{self, NowPlaying};

const ACCENT: Color = Color::Rgb(255, 64, 64);
const DIM: Color = Color::Rgb(110, 110, 120);
const TEXT: Color = Color::Rgb(220, 220, 225);
/// Popups over the video need a solid background: a cell left at the
/// default style is never written, and the video's picture would show
/// through it.
const POPUP_BG: Color = Color::Rgb(22, 22, 30);

/// Where everything goes on the now-playing screen.
pub struct Areas {
    pub header: Rect,
    pub video: Rect,
    pub progress: Rect,
    pub controls: Rect,
}

pub fn areas(area: Rect, fullscreen: bool) -> Areas {
    if fullscreen {
        let none = Rect::new(area.x, area.y, 0, 0);
        return Areas {
            header: none,
            video: area,
            progress: none,
            controls: none,
        };
    }
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // header
            Constraint::Min(3),    // video
            Constraint::Length(1), // progress
            Constraint::Length(1), // controls
        ])
        .split(area);
    Areas {
        header: rows[0],
        video: rows[1],
        progress: rows[2],
        controls: rows[3],
    }
}

/// The video's rectangle, in tplay's terms.
pub fn video_rect(area: Rect, fullscreen: bool) -> tplay::Rect {
    let v = areas(area, fullscreen).video;
    tplay::Rect {
        x: v.x,
        y: v.y,
        width: v.width,
        height: v.height,
    }
}

const HELP: &[(&str, &str)] = &[
    ("space / k", "Play / pause"),
    ("← / →", "Back / forward 5 s"),
    ("j / l", "Back / forward 10 s"),
    ("Shift+1 … 9", "Jump to 10% … 90%"),
    ("↑ / ↓", "Volume"),
    ("m", "Mute"),
    ("n / p", "Next / previous video"),
    ("3 / 4 / 5", "Blocks / half blocks / sextants"),
    ("g", "Grayscale"),
    ("f", "Fullscreen"),
    ("?", "This help"),
    ("q / Esc", "Back to browsing"),
];

/// Where the help popup goes (it is drawn over the video).
pub fn help_area(area: Rect) -> Rect {
    let width = 54.min(area.width);
    let height = (HELP.len() as u16 + 2).min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

pub fn help_rect(area: Rect) -> tplay::Rect {
    let r = help_area(area);
    tplay::Rect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let Some(np) = app.now_playing.as_ref() else {
        return;
    };
    let a = areas(area, np.fullscreen);
    if !np.fullscreen {
        render_header(frame, np, a.header);
        render_progress(frame, np, a.progress);
        render_controls(frame, np, a.controls);
    }
    if app.player_help {
        render_help(frame, area);
    }
}

fn render_header(frame: &mut Frame, np: &NowPlaying, area: Rect) {
    let item = np.current();
    let position = format!(" {} / {} ", np.index + 1, np.queue.len());
    let mut spans = vec![
        Span::styled(
            " ▶ ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            item.title.clone(),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if let Some(channel) = &item.channel {
        spans.push(Span::styled(
            format!("  ·  {channel}"),
            Style::default().fg(DIM),
        ));
    }
    let width = area.width.saturating_sub(position.chars().count() as u16);
    frame.render_widget(
        Paragraph::new(Line::from(spans)),
        Rect::new(area.x, area.y, width, 1),
    );
    if np.queue.len() > 1 {
        frame.render_widget(
            Paragraph::new(Span::styled(position, Style::default().fg(DIM)))
                .alignment(Alignment::Right),
            area,
        );
    }
}

fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn render_progress(frame: &mut Frame, np: &NowPlaying, area: Rect) {
    let position = clock(np.status.position);
    let (total, fraction) = match np.status.duration {
        Some(d) if !d.is_zero() => (
            clock(d),
            (np.status.position.as_secs_f64() / d.as_secs_f64()).clamp(0.0, 1.0),
        ),
        _ => ("LIVE".to_string(), 0.0),
    };
    let left = format!(" {position} ");
    let right = format!(" {total} ");
    let bar_width = (area.width as usize).saturating_sub(left.len() + right.len());
    let filled = ((bar_width as f64) * fraction).round() as usize;
    let filled = filled.min(bar_width.saturating_sub(1));
    let line = Line::from(vec![
        Span::styled(left, Style::default().fg(TEXT)),
        Span::styled("━".repeat(filled), Style::default().fg(ACCENT)),
        Span::styled(
            if bar_width > 0 { "●" } else { "" },
            Style::default().fg(Color::White),
        ),
        Span::styled(
            "─".repeat(bar_width.saturating_sub(filled + 1)),
            Style::default().fg(Color::Rgb(60, 60, 70)),
        ),
        Span::styled(right, Style::default().fg(DIM)),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn render_controls(frame: &mut Frame, np: &NowPlaying, area: Rect) {
    let volume = if np.muted {
        "muted".to_string()
    } else {
        format!("vol {:.0}%", np.volume)
    };
    let right = format!("{}  ·  {volume} ", playback::mode_label(np.mode));

    let (icon, state, color) = match &np.status.state {
        State::Loading => ("…", "Loading".to_string(), Color::Yellow),
        State::Playing => ("▶", "Playing".to_string(), TEXT),
        State::Paused => ("⏸", "Paused".to_string(), Color::Yellow),
        State::Ended => ("■", "Ended".to_string(), DIM),
        State::Finished => ("■", "Stopped".to_string(), DIM),
        State::Failed(error) => ("✖", format!("Couldn't play: {error}"), ACCENT),
    };
    let mut left = vec![Span::styled(
        format!(" {icon} {state}"),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )];
    if let Some((message, _)) = &np.flash {
        left.push(Span::styled(
            format!("   {message}"),
            Style::default().fg(Color::Cyan),
        ));
    } else {
        // Key hints, most useful first, as many as fit beside the status.
        let mut hints: Vec<(&str, &str)> = vec![
            ("space", "pause"),
            ("←→", "seek"),
            ("?", "keys"),
            ("q", "back"),
        ];
        if np.queue.len() > 1 {
            hints.insert(2, ("n p", "next/prev"));
        }
        hints.extend([("↑↓", "volume"), ("f", "fullscreen")]);
        let used = |spans: &[Span]| {
            spans
                .iter()
                .map(|s| s.content.chars().count())
                .sum::<usize>()
        };
        let room = (area.width as usize).saturating_sub(right.chars().count() + 2);
        left.push(Span::raw("  "));
        for (key, label) in hints {
            let cost = key.chars().count() + label.chars().count() + 4;
            if used(&left) + cost > room {
                break;
            }
            left.push(Span::styled(format!(" {key}"), Style::default().fg(TEXT)));
            left.push(Span::styled(
                format!(" {label}  "),
                Style::default().fg(DIM),
            ));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(left)), area);

    frame.render_widget(
        Paragraph::new(Span::styled(right, Style::default().fg(DIM))).alignment(Alignment::Right),
        area,
    );
}

fn render_help(frame: &mut Frame, area: Rect) {
    let popup = help_area(area);
    frame.render_widget(Clear, popup);
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::styled(
                    format!(" {key:>13} "),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!(" {what}"), Style::default().fg(TEXT)),
            ])
        })
        .collect();
    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(POPUP_BG))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .style(Style::default().bg(POPUP_BG))
                    .border_style(Style::default().fg(DIM))
                    .title(Span::styled(
                        " Player keys ",
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    )),
            ),
        popup,
    );
}
