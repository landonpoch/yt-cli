//! The mini player: a strip along the bottom of the other screens while a
//! video plays on, with the video in its right corner. As on the now-playing
//! screen, tplay draws the video itself; this leaves its cells blank.

use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::app::{App, Hit, HitArea};
use crate::ui::{self, player, theme};

/// Rows for the slim bar, without a picture: a rule, the title, the progress.
const BAR_ROWS: u16 = 3;
/// Rows the screen above needs for a picture to be worth its space.
const MIN_MAIN_ROWS: u16 = 14;
/// Columns the window needs for one.
const MIN_COLUMNS: u16 = 70;

/// Where everything goes while the mini player shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Areas {
    /// What's left for the screen being browsed.
    pub main: Rect,
    pub strip: Rect,
    /// The video; None when it's hidden or there's no room.
    pub picture: Option<Rect>,
}

/// `font`: the terminal's character size in pixels, if known.
pub fn areas(area: Rect, show_picture: bool, font: Option<(u16, u16)>) -> Areas {
    let rows = (area.height / 3).clamp(6, 14);
    let fits = area.width >= MIN_COLUMNS && area.height > rows + MIN_MAIN_ROWS;
    let strip_rows = if show_picture && fits {
        rows + 1
    } else {
        BAR_ROWS.min(area.height)
    };
    let main = Rect::new(area.x, area.y, area.width, area.height - strip_rows);
    let strip = Rect::new(area.x, main.bottom(), area.width, strip_rows);
    let picture = (show_picture && fits).then(|| {
        let columns = ui::picture_columns(rows, font).clamp(1, area.width / 2);
        Rect::new(strip.right() - columns, strip.y + 1, columns, rows)
    });
    Areas {
        main,
        strip,
        picture,
    }
}

/// Cells for tplay to sit in without a picture: covered, so it draws nothing.
/// (It can't have an empty rectangle.)
pub fn parking_rect(strip: Rect) -> Rect {
    Rect::new(strip.x, strip.bottom().saturating_sub(1), 2, 1)
}

pub fn render(frame: &mut Frame, app: &mut App, areas: &Areas) {
    let Some(np) = app.now_playing.as_ref() else {
        return;
    };
    let strip = areas.strip;
    if strip.height < BAR_ROWS {
        return;
    }
    frame.render_widget(
        Paragraph::new(Span::styled(
            "─".repeat(strip.width as usize),
            theme::faint(),
        )),
        Rect::new(strip.x, strip.y, strip.width, 1),
    );

    // Left of the picture; without one, the whole width.
    let width = areas
        .picture
        .map_or(strip.width, |p| p.x.saturating_sub(strip.x + 1));
    let row = |n: u16| Rect::new(strip.x, strip.y + 1 + n, width, 1);

    let item = np.current();
    // Most useful first. (Without room for a picture, `V` shows nothing yet.)
    let mut keys = vec![("b", "full size")];
    if !np.mini_picture {
        keys.push(("V", "show video"));
    }
    keys.push(("space", "pause"));
    if np.has_next() {
        keys.push(("n", "next"));
    }
    if areas.picture.is_some() {
        keys.push(("V", "hide video"));
    }
    keys.push(("X", "stop"));
    // As many hints as fit.
    let hints = |room: usize| {
        let mut line = Line::default();
        for (key, label) in &keys {
            let pair = theme::hint(key, label);
            let cost: usize = pair.iter().map(Span::width).sum();
            if line.width() + cost > room {
                break;
            }
            line.spans.extend(pair);
        }
        line
    };

    let progress = if areas.picture.is_some() {
        frame.render_widget(player::title_line(np), row(0));
        let mut about = Vec::new();
        about.extend(item.channel.clone());
        if np.queue.len() > 1 {
            about.push(format!("{} / {}", np.index + 1, np.queue.len()));
        }
        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("   {}", about.join("  ·  ")),
                theme::muted(),
            )),
            row(1),
        );
        let mut state = Line::from(player::state_span(np));
        if let Some((message, _)) = &np.flash {
            state.push_span(Span::styled(
                format!("   {message}"),
                Style::default().fg(theme::INFO),
            ));
        }
        frame.render_widget(state, row(2));
        frame.render_widget(hints(width as usize), row(5));
        row(3)
    } else {
        // The title, and on the right the last change, the state when it isn't
        // just playing, or the keys.
        let right = match &np.flash {
            Some((message, _)) => Line::from(Span::styled(
                format!("{message} "),
                Style::default().fg(theme::INFO),
            )),
            None if np.status.state != tplay::State::Playing => player::state_span(np).into(),
            None => hints(width as usize / 2),
        };
        let title = row(0);
        let right_width = (right.width() as u16).min(title.width);
        frame.render_widget(
            player::title_line(np),
            Rect::new(title.x, title.y, title.width - right_width, 1),
        );
        frame.render_widget(Paragraph::new(right).alignment(Alignment::Right), title);
        // Clear of the parked video.
        let mut progress = row(1);
        progress.x += 2;
        progress.width = progress.width.saturating_sub(2);
        progress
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_areas_fill_the_window_without_overlap() {
        for (width, height) in [(200, 60), (120, 32), (80, 24), (70, 21), (40, 12), (5, 2)] {
            for show in [true, false] {
                let area = Rect::new(0, 0, width, height);
                let a = areas(area, show, Some((10, 20)));
                assert_eq!(a.main.height + a.strip.height, height);
                assert_eq!(a.strip.bottom(), height);
                if let Some(picture) = a.picture {
                    assert!(show && a.main.height >= MIN_MAIN_ROWS);
                    assert_eq!(picture.intersection(a.strip), picture);
                    assert!(picture.y > a.strip.y && picture.width <= width / 2);
                }
            }
        }
    }

    #[test]
    fn test_picture_needs_room() {
        let picture = |w, h| areas(Rect::new(0, 0, w, h), true, None).picture;
        assert!(picture(80, 24).is_some());
        assert!(picture(60, 24).is_none());
        assert!(picture(80, 18).is_none());
    }
}
