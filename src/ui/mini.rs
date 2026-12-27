//! The mini player, beside the other screens while a video plays on: a pane on
//! the right, or a strip along the bottom of a narrow window. As on the
//! now-playing screen, tplay draws the video itself; this leaves its cells
//! alone.

use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use crate::app::{App, Hit, HitArea};
use crate::lineup::Lineup;
use crate::playback::{NowPlaying, QueueItem};
use crate::ui::{self, player, theme};

/// Rows for the slim bar, without a picture: a rule, the title, the progress.
const BAR_ROWS: u16 = 3;
/// From this many columns, the player gets a pane on the right.
const PANE_MIN_COLUMNS: u16 = 110;
/// Rows the pane needs.
const PANE_MIN_ROWS: u16 = 20;
/// In narrower windows it's a strip along the bottom: the rows the screen
/// above needs for a picture to be worth its space, and the window's columns.
const MIN_MAIN_ROWS: u16 = 14;
const MIN_COLUMNS: u16 = 70;

/// How the mini player shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// On the right: the video, with its details below.
    Pane,
    /// Along the bottom, with the video in the corner.
    Strip,
    /// Along the bottom, without the video.
    Bar,
}

/// Where everything goes while the mini player shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Areas {
    /// What's left for the screen being browsed.
    pub main: Rect,
    pub shape: Shape,
    /// The mini player.
    pub player: Rect,
    /// The video; None when it's hidden or there's no room.
    pub picture: Option<Rect>,
}

/// `font`: the terminal's character size in pixels, if known.
pub fn areas(area: Rect, show_picture: bool, font: Option<(u16, u16)>) -> Areas {
    if show_picture && area.width >= PANE_MIN_COLUMNS && area.height >= PANE_MIN_ROWS {
        return pane_areas(area, font);
    }
    let rows = (area.height / 3).clamp(6, 14);
    let fits = area.width >= MIN_COLUMNS && area.height > rows + MIN_MAIN_ROWS;
    let (shape, height) = if show_picture && fits {
        (Shape::Strip, rows + 1)
    } else {
        (Shape::Bar, BAR_ROWS.min(area.height))
    };
    let main = Rect::new(area.x, area.y, area.width, area.height - height);
    let player = Rect::new(area.x, main.bottom(), area.width, height);
    let picture = (shape == Shape::Strip).then(|| {
        let columns = ui::picture_columns(rows, font).clamp(1, area.width / 2);
        Rect::new(player.right() - columns, player.y + 1, columns, rows)
    });
    Areas {
        main,
        shape,
        player,
        picture,
    }
}

fn pane_areas(area: Rect, font: Option<(u16, u16)>) -> Areas {
    // One column of it is the line between the two.
    let width = (area.width * 2 / 5).min(90);
    let main = Rect::new(area.x, area.y, area.width - width, area.height);
    let player = Rect::new(main.right(), area.y, width, area.height);
    // As wide as the pane, unless that leaves too little for the details.
    let rows = (1..=area.height / 2)
        .rev()
        .find(|&rows| ui::picture_columns(rows, font) < width)
        .unwrap_or(1);
    Areas {
        main,
        shape: Shape::Pane,
        player,
        picture: Some(Rect::new(player.x + 1, player.y, width - 1, rows)),
    }
}

/// Cells for tplay to sit in without a picture: covered, so it draws nothing.
/// (It can't have an empty rectangle.)
pub fn parking_rect(bar: Rect) -> Rect {
    Rect::new(bar.x, bar.bottom().saturating_sub(1), 2, 1)
}

/// The keys that work now, most useful first.
fn keys(np: &NowPlaying, lineup: &Lineup) -> Vec<(&'static str, &'static str)> {
    let mut keys = vec![("b", "full size")];
    if !np.mini_picture {
        keys.push(("V", "show video"));
    }
    keys.push(("space", "pause"));
    if lineup.has_next() {
        keys.push(("n", "next"));
    }
    keys.push(("Q", "queue"));
    if np.mini_picture {
        keys.push(("V", "hide video"));
    }
    keys.push(("X", "stop"));
    keys
}

/// Key hints on one line, as many as fit.
fn hints(np: &NowPlaying, lineup: &Lineup, room: u16) -> Line<'static> {
    let mut line = Line::default();
    for (key, label) in keys(np, lineup) {
        let pair = theme::hint(key, label);
        let cost: usize = pair.iter().map(Span::width).sum();
        if line.width() + cost > room as usize {
            break;
        }
        line.spans.extend(pair);
    }
    line
}

/// Playing, paused, ... and the last change (volume, seeking).
fn state_line(np: &NowPlaying) -> Line<'static> {
    let mut line = Line::from(player::state_span(np));
    if let Some((message, _)) = &np.flash {
        line.push_span(Span::styled(
            format!("   {message}"),
            Style::default().fg(theme::INFO),
        ));
    }
    line
}

/// The channel, and the place in the playlist.
fn about_line(np: &NowPlaying, lineup: &Lineup) -> Line<'static> {
    let mut about = Vec::new();
    about.extend(np.current().channel.clone());
    if let Some((at, total)) = lineup.position() {
        about.push(format!("{at} / {total}"));
    } else if lineup.is_playing_queued() {
        about.push("from the queue".to_string());
    }
    Line::styled(about.join("  ·  "), theme::muted())
}

pub fn render(frame: &mut Frame, app: &mut App, areas: &Areas) {
    let Some(np) = app.now_playing.as_ref() else {
        return;
    };
    if areas.player.height < BAR_ROWS {
        return;
    }
    let progress = match areas.shape {
        Shape::Pane => render_pane(frame, np, &app.lineup, areas),
        Shape::Strip => render_strip(frame, np, &app.lineup, areas),
        Shape::Bar => render_bar(frame, np, &app.lineup, areas.player),
    };
    let bar = player::render_progress(frame, np, progress, app.drag_seek);

    app.hits.push(HitArea {
        area: bar,
        hit: Hit::Progress,
    });
    if let Some(area) = areas.picture {
        app.hits.push(HitArea {
            area,
            hit: Hit::Video,
        });
        // The video's cells are tplay's. Blank isn't enough: ratatui sends a
        // cell again when something wide before it changes, as a thumbnail
        // coming into view does. (Not while a popup covers the video: its
        // cells have to be cleared when it closes.)
        if np.overlays().is_empty() {
            let buffer = frame.buffer_mut();
            for position in area.intersection(buffer.area).positions() {
                buffer[position].set_skip(true);
            }
        }
    }
}

/// Draws the pane on the right, but for the progress bar: returns its place.
fn render_pane(frame: &mut Frame, np: &NowPlaying, lineup: &Lineup, areas: &Areas) -> Rect {
    let pane = areas.player;
    frame.render_widget(
        Block::default()
            .borders(Borders::LEFT)
            .border_style(theme::faint()),
        pane,
    );
    let top = areas.picture.map_or(pane.y, |p| p.bottom());
    // Below the picture, with a margin on both sides.
    let details = Rect::new(
        pane.x + 2,
        top + 1,
        pane.width.saturating_sub(3),
        pane.bottom().saturating_sub(top + 1),
    );
    let row = |n: u16| Rect::new(details.x, details.y + n, details.width, 1).intersection(details);

    let title = ui::wrap(&np.current().title, details.width as usize, 2);
    let title_rows = title.len() as u16;
    for (n, line) in (0..).zip(title) {
        frame.render_widget(Line::styled(line, theme::title()), row(n));
    }
    frame.render_widget(about_line(np, lineup), row(title_rows));
    // These have a column of margin of their own.
    let wide = |r: Rect| Rect::new(r.x - 1, r.y, r.width + 1, r.height);
    frame.render_widget(state_line(np), wide(row(title_rows + 2)));
    let progress = wide(row(title_rows + 3));

    let hints_row = title_rows + 5;
    frame.render_widget(hints(np, lineup, details.width), wide(row(hints_row)));

    // What plays next, in the space that's left.
    let heading = |text| {
        Line::styled(
            text,
            Style::default().fg(theme::DIM).add_modifier(Modifier::BOLD),
        )
    };
    let entry = |item: &QueueItem| {
        Line::styled(
            ui::truncate(&item.title, details.width as usize),
            theme::muted(),
        )
    };
    let mut next = Vec::new();
    if lineup.queue().len() > 0 {
        next.push(heading("QUEUE"));
        next.extend(lineup.queue().map(entry));
        next.push(Line::default());
    }
    let room = details.height as usize;
    if !lineup.rest().is_empty() {
        next.push(heading("UP NEXT"));
        next.extend(lineup.rest().iter().take(room).map(entry));
    }
    let list_top = details.y + hints_row + 2;
    frame.render_widget(
        Paragraph::new(next),
        Rect::new(
            details.x,
            list_top,
            details.width,
            details.bottom().saturating_sub(list_top),
        )
        .intersection(details),
    );
    progress
}

fn render_rule(frame: &mut Frame, area: Rect) {
    frame.render_widget(
        Paragraph::new(Span::styled(
            "─".repeat(area.width as usize),
            theme::faint(),
        )),
        Rect::new(area.x, area.y, area.width, 1),
    );
}

/// Draws the strip along the bottom, but for the progress bar.
fn render_strip(frame: &mut Frame, np: &NowPlaying, lineup: &Lineup, areas: &Areas) -> Rect {
    let strip = areas.player;
    render_rule(frame, strip);
    // Left of the picture.
    let right = areas.picture.map_or(strip.right(), |p| p.x);
    let width = right.saturating_sub(strip.x + 1);
    let row = |n: u16| Rect::new(strip.x, strip.y + 1 + n, width, 1);

    frame.render_widget(player::title_line(np), row(0));
    let mut about = about_line(np, lineup);
    about.spans.insert(0, Span::raw("   "));
    frame.render_widget(about, row(1));
    frame.render_widget(state_line(np), row(2));
    frame.render_widget(hints(np, lineup, width), row(5));
    row(3)
}

/// Draws the slim bar along the bottom, but for the progress bar.
fn render_bar(frame: &mut Frame, np: &NowPlaying, lineup: &Lineup, bar: Rect) -> Rect {
    render_rule(frame, bar);
    let title = Rect::new(bar.x, bar.y + 1, bar.width, 1);
    // The title, and on the right the last change, the state when it isn't
    // just playing, or the keys.
    let right = match &np.flash {
        Some((message, _)) => Line::from(Span::styled(
            format!("{message} "),
            Style::default().fg(theme::INFO),
        )),
        None if np.status.state != tplay::State::Playing => player::state_span(np).into(),
        None => hints(np, lineup, bar.width / 2),
    };
    let right_width = (right.width() as u16).min(title.width);
    frame.render_widget(
        player::title_line(np),
        Rect::new(title.x, title.y, title.width - right_width, 1),
    );
    frame.render_widget(Paragraph::new(right).alignment(Alignment::Right), title);
    // Clear of the parked video.
    Rect::new(bar.x + 2, bar.y + 2, bar.width.saturating_sub(2), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_areas_fill_the_window_without_overlap() {
        for (width, height) in [
            (250, 70),
            (160, 45),
            (110, 20),
            (109, 40),
            (80, 24),
            (40, 12),
            (5, 2),
        ] {
            for show in [true, false] {
                let area = Rect::new(0, 0, width, height);
                let a = areas(area, show, Some((10, 20)));
                assert_eq!(a.main.area() + a.player.area(), area.area());
                assert!(a.main.intersection(a.player).is_empty());
                assert_eq!(a.picture.is_some(), a.shape != Shape::Bar);
                if let Some(picture) = a.picture {
                    assert!(show && !picture.is_empty());
                    assert_eq!(picture.intersection(a.player), picture);
                }
            }
        }
    }

    #[test]
    fn test_shape_suits_the_window() {
        let shape = |w, h| areas(Rect::new(0, 0, w, h), true, None).shape;
        assert_eq!(shape(160, 45), Shape::Pane);
        assert_eq!(shape(80, 24), Shape::Strip);
        assert_eq!(shape(60, 24), Shape::Bar);
        assert_eq!(shape(80, 18), Shape::Bar);
    }
}
