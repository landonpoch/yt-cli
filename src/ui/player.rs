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

use crate::app::{App, Hit, HitArea};
use crate::lineup::Lineup;
use crate::playback::{self, NowPlaying};

use crate::ui::theme::{ACCENT, DIM, FAINT, INFO, SURFACE as POPUP_BG, TEXT, WARN};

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

/// A rectangle in tplay's terms.
pub fn to_tplay(r: Rect) -> tplay::Rect {
    tplay::Rect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

/// The video's rectangle, in tplay's terms.
pub fn video_rect(area: Rect, fullscreen: bool) -> tplay::Rect {
    to_tplay(areas(area, fullscreen).video)
}

const HELP: &[(&str, &str)] = &[
    ("space / k", "Play / pause"),
    ("← / →", "Back / forward 5 s"),
    ("j / l", "Back / forward 10 s"),
    ("Shift+1 … 9", "Jump to 10% … 90%"),
    ("↑ / ↓", "Volume"),
    ("m", "Mute"),
    ("n / p", "Next / previous video"),
    ("Q", "Queue: what plays next"),
    ("3 / 4 / 5", "Blocks / half blocks / sextants"),
    ("v", "Real pixels on / off (kitty, Ghostty)"),
    ("g", "Grayscale"),
    ("f", "Fullscreen"),
    ("b", "Keep browsing while it plays"),
    ("D", "Download to the current directory"),
    ("A", "Download just the sound (mp3)"),
    ("?", "This help"),
    ("q / Esc", "Back to browsing"),
    ("Mouse", "Bar: seek · video: pause · wheel: volume"),
];

/// Where the help popup goes (it is drawn over the video).
pub fn help_area(area: Rect) -> Rect {
    let width = 60.min(area.width);
    let height = (HELP.len() as u16 + 2).min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

pub fn render(frame: &mut Frame, app: &mut App, area: Rect) {
    let Some(np) = app.now_playing.as_ref() else {
        return;
    };
    let a = areas(area, np.fullscreen);
    let mut hits = vec![HitArea {
        area: a.video,
        hit: Hit::Video,
    }];
    if !np.fullscreen {
        render_header(frame, np, &app.lineup, a.header);
        let bar = render_progress(frame, np, a.progress, app.drag_seek);
        hits.push(HitArea {
            area: bar,
            hit: Hit::Progress,
        });
        render_controls(frame, np, &app.lineup, a.controls);
    }
    if app.player_help {
        render_help(frame, area);
    }
    app.hits.extend(hits);
}

/// The playing video's title and channel.
pub fn title_line(np: &NowPlaying) -> Line<'static> {
    let item = np.current();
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
    Line::from(spans)
}

fn render_header(frame: &mut Frame, np: &NowPlaying, lineup: &Lineup, area: Rect) {
    let position = match lineup.position() {
        Some((at, total)) => format!(" {at} / {total} "),
        None if lineup.is_playing_queued() => " from the queue ".to_string(),
        None => String::new(),
    };
    let width = area.width.saturating_sub(position.chars().count() as u16);
    frame.render_widget(
        Paragraph::new(title_line(np)),
        Rect::new(area.x, area.y, width, 1),
    );
    if !position.is_empty() {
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

/// Draws the progress bar and returns the bar's own area (for clicks).
/// While the viewer drags along it, `dragging` (0.0..1.0) is shown instead
/// of the playing position.
pub fn render_progress(
    frame: &mut Frame,
    np: &NowPlaying,
    area: Rect,
    dragging: Option<f64>,
) -> Rect {
    let duration = np.status.duration.filter(|d| !d.is_zero());
    let shown = match (dragging, duration) {
        (Some(f), Some(d)) => Duration::from_secs_f64(d.as_secs_f64() * f),
        _ => np.status.position,
    };
    let (total, fraction) = match duration {
        Some(d) => (
            clock(d),
            (shown.as_secs_f64() / d.as_secs_f64()).clamp(0.0, 1.0),
        ),
        None => ("LIVE".to_string(), 0.0),
    };
    let left = format!(" {} ", clock(shown));
    let right = format!(" {total} ");
    let left_width = left.len();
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
            Style::default().fg(FAINT),
        ),
        Span::styled(right, Style::default().fg(DIM)),
    ]);
    frame.render_widget(Paragraph::new(line), area);
    Rect::new(area.x + left_width as u16, area.y, bar_width as u16, 1)
}

/// Whether it's playing, paused, loading or failed.
pub fn state_span(np: &NowPlaying) -> Span<'static> {
    let (icon, state, color) = match &np.status.state {
        State::Loading => ("…", "Loading".to_string(), WARN),
        State::Playing => ("▶", "Playing".to_string(), TEXT),
        State::Paused => ("⏸", "Paused".to_string(), WARN),
        State::Ended => ("■", "Ended".to_string(), DIM),
        State::Finished => ("■", "Stopped".to_string(), DIM),
        State::Failed(error) => ("✖", format!("Couldn't play: {error}"), ACCENT),
        // A state a newer tplay adds: shown as it names it.
        other => ("•", format!("{other:?}"), DIM),
    };
    Span::styled(
        format!(" {icon} {state}"),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )
}

fn render_controls(frame: &mut Frame, np: &NowPlaying, lineup: &Lineup, area: Rect) {
    let volume = if np.muted {
        "muted".to_string()
    } else {
        format!("vol {:.0}%", np.volume)
    };
    let right = format!("{}  ·  {volume} ", playback::mode_label(np.mode));

    let mut left = vec![state_span(np)];
    if let Some((message, _)) = &np.flash {
        left.push(Span::styled(
            format!("   {message}"),
            Style::default().fg(INFO),
        ));
    } else {
        // Key hints, most useful first, as many as fit beside the status.
        let mut hints: Vec<(&str, &str)> = vec![
            ("space", "pause"),
            ("←→", "seek"),
            ("b", "browse"),
            ("?", "keys"),
            ("q", "back"),
        ];
        if lineup.has_next() || lineup.position().is_some() {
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
