use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};

use crate::app::App;
use crate::ui;
use crate::ui::theme;

pub fn render(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // app bar + rule
            Constraint::Min(10),   // detail content
            Constraint::Length(1), // status bar
        ])
        .split(area);

    render_header(frame, app, chunks[0]);
    render_detail_content(frame, app, chunks[1]);
    render_status_bar(frame, app, chunks[2]);
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let title = match &app.detail {
        Some(d) => d.title.as_deref().unwrap_or("Video"),
        None => "Loading…",
    };
    let header = Paragraph::new(vec![
        Line::from(vec![
            theme::brand(),
            Span::raw("  "),
            Span::styled(title.to_string(), theme::title()),
        ]),
        Line::from(Span::styled(
            "─".repeat(area.width as usize),
            theme::faint(),
        )),
    ]);
    frame.render_widget(header, area);
    let back: Vec<Span> = theme::hint("esc", "back").into_iter().collect();
    frame.render_widget(
        Paragraph::new(Line::from(back)).alignment(Alignment::Right),
        Rect::new(area.x, area.y, area.width, 1),
    );
}

fn render_detail_content(frame: &mut Frame, app: &mut App, area: Rect) {
    let inner = Rect::new(
        area.x + 2,
        area.y + 1,
        area.width.saturating_sub(4),
        area.height.saturating_sub(1),
    );

    let detail = match &app.detail {
        Some(d) => d,
        None => {
            let loading = Paragraph::new("Loading…").style(theme::muted());
            frame.render_widget(loading, inner);
            return;
        }
    };

    // Split into thumbnail + info (top) and description (bottom)
    let has_thumb =
        app.thumbnails.has_picker() && detail.id.as_deref().map_or(false, |id| !id.is_empty());

    // A fixed number of text lines tall (it grows with the font), at
    // 16:9 for the character shape.
    let thumb_rows = 14.min(inner.height.saturating_sub(5)).max(6);
    let thumb_cols =
        (ui::picture_columns(thumb_rows, app.thumbnails.font_size()) + 2).min(inner.width / 2);
    let content_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(if has_thumb { thumb_rows } else { 6 }),
            Constraint::Min(5),
        ])
        .split(inner);

    // Top section: thumbnail + metadata
    let top = content_chunks[0];
    let (thumb_area, meta_area) = if has_thumb {
        let h_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(thumb_cols), Constraint::Min(20)])
            .split(top);
        (Some(h_chunks[0]), h_chunks[1])
    } else {
        (None, top)
    };

    // Render thumbnail
    if let Some(thumb_area) = thumb_area {
        let video_id = detail.id.as_deref().unwrap_or("");
        if !video_id.is_empty() {
            let thumb_inner = Rect::new(
                thumb_area.x + 1,
                thumb_area.y,
                thumb_area.width.saturating_sub(2),
                thumb_area.height,
            );
            if !app
                .thumbnails
                .render(video_id, thumb_inner, frame.buffer_mut())
            {
                let placeholder = Paragraph::new("  …").style(theme::faint());
                frame.render_widget(placeholder, thumb_inner);
            }
        }
    }

    // Metadata
    let channel = detail.channel.as_deref().unwrap_or("Unknown");
    let subs = detail
        .channel_follower_count
        .map(|c| ui::format_view_count(c).replace(" views", " subscribers"))
        .unwrap_or_default();
    let views = detail
        .view_count
        .map(|v| ui::format_view_count(v))
        .unwrap_or_default();
    let likes = detail
        .like_count
        .map(|l| ui::format_view_count(l).replace(" views", " likes"))
        .unwrap_or_default();
    let duration = detail
        .duration
        .map(|d| ui::format_duration(d))
        .unwrap_or_default();
    let date = detail.format_upload_date();
    let comments = detail
        .comment_count
        .map(|c| format!("{c} comments"))
        .unwrap_or_default();
    let categories = detail
        .categories
        .as_ref()
        .map(|c| c.join(", "))
        .unwrap_or_default();

    let stats: Vec<String> = [duration, views, likes]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    let mut when = Vec::new();
    if !date.is_empty() {
        when.push(format!("Uploaded {date}"));
    }
    if !comments.is_empty() {
        when.push(comments);
    }
    let mut meta_lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(
                channel,
                Style::default()
                    .fg(theme::INFO)
                    .add_modifier(Modifier::BOLD),
            ),
            if subs.is_empty() {
                Span::raw("")
            } else {
                Span::styled(format!("  ·  {subs}"), theme::muted())
            },
        ]),
        Line::from(""),
        Line::from(Span::styled(stats.join("  ·  "), theme::text())),
        Line::from(Span::styled(when.join("  ·  "), theme::muted())),
    ];
    if !categories.is_empty() {
        meta_lines.push(Line::from(Span::styled(categories, theme::dim())));
    }

    frame.render_widget(Paragraph::new(meta_lines), meta_area);

    // Description section (scrollable)
    let desc_area = content_chunks[1];
    let description = detail.description.as_deref().unwrap_or("No description");

    let desc_block = Block::default()
        .borders(Borders::TOP)
        .border_style(theme::faint())
        .title(Span::styled(
            " DESCRIPTION ",
            Style::default().fg(theme::DIM).add_modifier(Modifier::BOLD),
        ));

    let desc_inner = desc_block.inner(desc_area);
    frame.render_widget(desc_block, desc_area);

    let desc = Paragraph::new(description)
        .style(theme::muted())
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0));

    frame.render_widget(desc, desc_inner);
}

fn render_status_bar(frame: &mut Frame, app: &App, area: Rect) {
    if let Some(message) =
        theme::status_message(app.error_message.as_deref(), app.notice.as_deref())
    {
        frame.render_widget(Paragraph::new(Line::from(message)), area);
        return;
    }
    if let Some(progress) = theme::downloads(&app.downloads) {
        frame.render_widget(Line::from(progress).alignment(Alignment::Right), area);
    }
    let mut hints = vec![
        theme::hint("enter", "play"),
        theme::hint("e", "queue"),
        theme::hint("j k", "scroll"),
        theme::hint("c", "channel"),
        theme::hint("s", app.save_hint()),
        theme::hint("D", "download"),
        theme::hint("A", "mp3"),
        theme::hint("y", "copy link"),
        theme::hint("esc", "back"),
    ];
    if let Some(label) = app.follow_hint() {
        hints.insert(3, theme::hint("S", label));
    }
    let hints: Vec<Span> = hints.into_iter().flatten().collect();
    frame.render_widget(Paragraph::new(Line::from(hints)), area);
}
