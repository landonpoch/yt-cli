use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};

use crate::app::App;
use crate::ui;

pub fn render(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // header
            Constraint::Min(10),   // detail content
            Constraint::Length(1), // status bar
        ])
        .split(area);

    render_header(frame, app, chunks[0]);
    render_detail_content(frame, app, chunks[1]);
    render_status_bar(frame, chunks[2]);
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let title = match &app.detail {
        Some(d) => d.title.as_deref().unwrap_or("Video Detail"),
        None => "Loading...",
    };
    let header = Paragraph::new(Line::from(vec![
        Span::styled(
            "yt-cli",
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(
            title,
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  [Esc: back]", Style::default().fg(Color::Yellow)),
    ]))
    .block(Block::default().borders(Borders::ALL));
    frame.render_widget(header, area);
}

fn render_detail_content(frame: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::default().borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let detail = match &app.detail {
        Some(d) => d,
        None => {
            let loading = Paragraph::new("Loading video details...")
                .style(Style::default().fg(Color::Yellow));
            frame.render_widget(loading, inner);
            return;
        }
    };

    // Split into thumbnail + info (top) and description (bottom)
    let has_thumb =
        app.thumbnails.has_picker() && detail.id.as_deref().map_or(false, |id| !id.is_empty());

    let content_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(if has_thumb { 10 } else { 6 }),
            Constraint::Min(5),
        ])
        .split(inner);

    // Top section: thumbnail + metadata
    let top = content_chunks[0];
    let (thumb_area, meta_area) = if has_thumb {
        let h_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(30), Constraint::Min(20)])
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
                let placeholder = Paragraph::new("  Loading thumbnail...")
                    .style(Style::default().fg(Color::DarkGray));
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

    let mut meta_lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(
                channel,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            if !subs.is_empty() {
                Span::styled(format!("  ·  {subs}"), Style::default().fg(Color::DarkGray))
            } else {
                Span::raw("")
            },
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled(format!("⏱  {duration}"), Style::default().fg(Color::White)),
            Span::raw("    "),
            Span::styled(format!("👁  {views}"), Style::default().fg(Color::White)),
            Span::raw("    "),
            Span::styled(format!("👍  {likes}"), Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled(format!("📅  {date}"), Style::default().fg(Color::DarkGray)),
            if !comments.is_empty() {
                Span::styled(
                    format!("    💬  {comments}"),
                    Style::default().fg(Color::DarkGray),
                )
            } else {
                Span::raw("")
            },
        ]),
    ];

    if !categories.is_empty() {
        meta_lines.push(Line::from(Span::styled(
            format!("🏷  {categories}"),
            Style::default().fg(Color::DarkGray),
        )));
    }

    frame.render_widget(Paragraph::new(meta_lines), meta_area);

    // Description section (scrollable)
    let desc_area = content_chunks[1];
    let description = detail.description.as_deref().unwrap_or("No description");

    let desc_block = Block::default()
        .borders(Borders::TOP)
        .title(" Description ")
        .title_style(Style::default().fg(Color::Gray));

    let desc_inner = desc_block.inner(desc_area);
    frame.render_widget(desc_block, desc_area);

    let desc = Paragraph::new(description)
        .style(Style::default().fg(Color::Gray))
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0));

    frame.render_widget(desc, desc_inner);
}

fn render_status_bar(frame: &mut Frame, area: Rect) {
    let hints = "Esc: back  Enter: play  c: channel  j/k: scroll desc  y: copy URL  s: save";
    frame.render_widget(
        Paragraph::new(Span::styled(hints, Style::default().fg(Color::DarkGray))),
        area,
    );
}
