//! The queue popup: what plays now, what's queued, and the rest of the
//! playlist.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use crate::app::App;
use crate::playback::QueueItem;
use crate::ui::{self, theme};

/// Where the popup goes. Its size doesn't depend on what's in it, so that it
/// keeps covering the same part of the video.
pub fn popup_area(area: Rect) -> Rect {
    let width = 80.min(area.width);
    let height = (area.height * 3 / 4).max(16).min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn heading(text: String) -> Line<'static> {
    Line::styled(
        format!(" {text}"),
        Style::default().fg(theme::DIM).add_modifier(Modifier::BOLD),
    )
}

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let popup = popup_area(area);
    frame.render_widget(Clear, popup);
    let background = Style::default().bg(theme::SURFACE);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::ACCENT))
        .title(Span::styled(" Queue ", theme::title()))
        .style(background);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    if inner.height < 4 {
        return;
    }
    let width = inner.width as usize;

    // On top: what's playing.
    let now = match &app.now_playing {
        Some(np) => Line::from(vec![
            Span::styled(" ▶ ", Style::default().fg(theme::ACCENT)),
            Span::styled(
                ui::truncate(&np.current().title, width.saturating_sub(4)),
                theme::title(),
            ),
        ]),
        None => Line::styled(" Nothing playing", theme::muted()),
    };
    frame.render_widget(now, Rect::new(inner.x, inner.y, inner.width, 1));

    // At the bottom: the keys.
    let keys: Vec<Span> = [
        ("enter", "play"),
        ("x", "remove"),
        ("c", "clear queue"),
        ("C", "clear playlist"),
        ("esc", "close"),
    ]
    .into_iter()
    .flat_map(|(key, label)| theme::hint(key, label))
    .collect();
    frame.render_widget(
        Line::from(keys),
        Rect::new(inner.x, inner.bottom() - 1, inner.width, 1),
    );

    // Between them, the lists.
    let lineup = &app.lineup;
    let mut selected_line = 0;
    let mut lines = vec![heading(format!("QUEUE  {}", lineup.queue().len()))];
    let row = |at: usize, item: &QueueItem| {
        let selected = at == app.queue_selected;
        let (bar, style) = if selected {
            ("▌", theme::title())
        } else {
            (" ", theme::text())
        };
        let channel = item.channel.as_deref().unwrap_or_default();
        let title = ui::truncate(&item.title, width.saturating_sub(4));
        let room = width.saturating_sub(Span::raw(&title).width() + 7);
        let mut line = Line::from(vec![
            Span::styled(bar, Style::default().fg(theme::ACCENT)),
            Span::styled(format!("  {title}"), style),
        ]);
        // The channel, when all of it fits.
        if !channel.is_empty() && Span::raw(channel).width() <= room {
            line.push_span(Span::styled(format!("  ·  {channel}"), theme::dim()));
        }
        if selected {
            line = line.style(Style::default().bg(theme::SELECTED_BG));
        }
        line
    };
    for (at, item) in lineup.queue().enumerate() {
        if at == app.queue_selected {
            selected_line = lines.len();
        }
        lines.push(row(at, item));
    }
    if lineup.queue().len() == 0 {
        lines.push(Line::styled(
            "   Empty. On a video, e adds it at the end, E plays it next.",
            theme::muted(),
        ));
    }
    let rest = lineup.rest();
    if !rest.is_empty() {
        lines.push(Line::default());
        lines.push(heading(format!("THEN, FROM THE PLAYLIST  {}", rest.len())));
        for (at, item) in (lineup.queue().len()..).zip(rest) {
            if at == app.queue_selected {
                selected_line = lines.len();
            }
            lines.push(row(at, item));
        }
    }
    let list = Rect::new(
        inner.x,
        inner.y + 2,
        inner.width,
        inner.height.saturating_sub(4),
    );
    // Keep the selection in view, with a line below it.
    let scroll = (selected_line + 2).saturating_sub(list.height as usize);
    frame.render_widget(Paragraph::new(lines).scroll((scroll as u16, 0)), list);
}
