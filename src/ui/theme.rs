//! Colors and small building blocks shared by every screen, so the app
//! looks like one thing.

use crate::download::{Download, Progress};
use ratatui::{
    style::{Color, Modifier, Style},
    text::Span,
};

/// The brand red: selection bars, the active tab, the progress bar.
pub const ACCENT: Color = Color::Rgb(255, 64, 64);
/// Body text, titles.
pub const TEXT: Color = Color::Rgb(226, 226, 232);
/// Secondary text: channel names, metadata.
pub const MUTED: Color = Color::Rgb(150, 150, 162);
/// Hints and labels.
pub const DIM: Color = Color::Rgb(104, 104, 118);
/// Rules and borders.
pub const FAINT: Color = Color::Rgb(58, 58, 70);
/// Background of the selected row.
pub const SELECTED_BG: Color = Color::Rgb(34, 34, 46);
/// Background of popups and badges.
pub const SURFACE: Color = Color::Rgb(24, 24, 32);
/// Links, names, highlights that aren't the accent.
pub const INFO: Color = Color::Rgb(120, 186, 255);
pub const WARN: Color = Color::Rgb(240, 192, 90);

pub fn text() -> Style {
    Style::default().fg(TEXT)
}

pub fn title() -> Style {
    Style::default()
        .fg(Color::White)
        .add_modifier(Modifier::BOLD)
}

pub fn muted() -> Style {
    Style::default().fg(MUTED)
}

pub fn dim() -> Style {
    Style::default().fg(DIM)
}

pub fn faint() -> Style {
    Style::default().fg(FAINT)
}

/// A key hint: the key, then what it does ("enter play").
pub fn hint(key: &str, label: &str) -> [Span<'static>; 2] {
    [
        Span::styled(format!(" {key}"), Style::default().fg(TEXT)),
        Span::styled(format!(" {label} "), dim()),
    ]
}

/// How far the running downloads are, for the status bar.
pub fn downloads(downloads: &[Download]) -> Option<Span<'static>> {
    let first = downloads.first()?;
    let progress = match first.progress {
        Progress::Starting => "…".to_string(),
        Progress::Percent(percent) => format!("{percent:.0}%"),
        Progress::Finishing => "finishing".to_string(),
    };
    let text = match downloads.len() {
        1 => format!("↓ {progress}  "),
        n => format!("↓ {progress} (1 of {n})  "),
    };
    Some(Span::styled(text, Style::default().fg(INFO)))
}

/// A status bar message: an error, or else a confirmation.
pub fn status_message(error: Option<&str>, notice: Option<&str>) -> Option<Span<'static>> {
    match (error, notice) {
        (Some(err), _) => Some(Span::styled(
            format!(" ✖ {err}"),
            Style::default().fg(ACCENT),
        )),
        (None, Some(note)) => Some(Span::styled(
            format!(" ✓ {note}"),
            Style::default().fg(INFO),
        )),
        (None, None) => None,
    }
}

/// The app's mark: a red play badge.
pub fn brand() -> Span<'static> {
    Span::styled(
        " ▶ yt-cli ",
        Style::default()
            .fg(Color::White)
            .bg(ACCENT)
            .add_modifier(Modifier::BOLD),
    )
}

/// A small label with a background ("10:35", "LIVE").
pub fn badge(label: &str, fg: Color, bg: Color) -> Span<'static> {
    Span::styled(
        format!(" {label} "),
        Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
    )
}
