use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Tabs, Wrap},
};

use unicode_width::UnicodeWidthStr;

use crate::app::{App, BrowseContext, Tab};
use crate::ui;

const ROW_HEIGHT: u16 = 7;
const THUMB_WIDTH: u16 = 24;

const SIDEBAR_WIDTH: u16 = 38;

pub fn render(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // tab bar + context
            Constraint::Min(5),    // video list
            Constraint::Length(1), // status bar
        ])
        .split(area);

    render_header(frame, app, chunks[0]);

    let in_channel = matches!(app.context, Some(BrowseContext::Channel { .. }));
    let on_saved_feed = app.active_tab == Tab::Saved
        && matches!(app.context, Some(BrowseContext::Feed { .. }) | None);
    if on_saved_feed {
        // Saved tab: channel list sidebar + videos
        let content_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(30)])
            .split(chunks[1]);
        render_saved_sidebar(frame, app, content_chunks[0]);
        render_video_list(frame, app, content_chunks[1]);
    } else if in_channel && app.channel_info.is_some() {
        let content_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(30)])
            .split(chunks[1]);
        render_channel_sidebar(frame, app, content_chunks[0]);
        render_video_list(frame, app, content_chunks[1]);
    } else {
        render_video_list(frame, app, chunks[1]);
    }

    render_status_bar(frame, app, chunks[2]);
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    if app.search_active {
        let input = Paragraph::new(Line::from(vec![
            Span::styled("Search: ", Style::default().fg(Color::Yellow)),
            Span::raw(&app.search_input),
            Span::styled("_", Style::default().fg(Color::Gray)),
        ]))
        .block(Block::default().borders(Borders::ALL).title("yt-cli"));
        frame.render_widget(input, area);
        return;
    }

    // Check if we're in a channel context
    let in_channel = matches!(app.context, Some(BrowseContext::Channel { .. }));

    let (tab_titles, selected_idx, context_title) = if in_channel {
        // Channel view: show channel tabs instead of root tabs
        use crate::app::ChannelTab;
        let channel_tabs = [
            ChannelTab::Videos,
            ChannelTab::Playlists,
            ChannelTab::Shorts,
        ];
        let current_tab = match &app.context {
            Some(BrowseContext::Channel { channel_tab, .. }) => *channel_tab,
            _ => ChannelTab::Videos,
        };
        let titles: Vec<Line> = channel_tabs
            .iter()
            .map(|t| {
                let label = match t {
                    ChannelTab::Videos => "Videos",
                    ChannelTab::Playlists => "Playlists",
                    ChannelTab::Shorts => "Shorts",
                };
                Line::from(label.to_string())
            })
            .collect();
        let idx = channel_tabs
            .iter()
            .position(|t| *t == current_tab)
            .unwrap_or(0);
        let name = match &app.context {
            Some(BrowseContext::Channel { name, .. }) => name.clone(),
            _ => String::new(),
        };
        let title = format!("{name}  [Esc: back]  /: search channel");
        (titles, idx, title)
    } else {
        // Root tabs
        let visible = Tab::visible_tabs(app.browser.is_some());
        let titles: Vec<Line> = visible
            .iter()
            .enumerate()
            .map(|(i, t)| Line::from(format!("{}:{}", i + 1, t.label())))
            .collect();
        let idx = visible
            .iter()
            .position(|t| *t == app.active_tab)
            .unwrap_or(0);
        let title = match &app.context {
            Some(ctx) => {
                let t = ctx.display_title();
                if !app.context_stack.is_empty() {
                    format!("{t}  [Esc: back]")
                } else {
                    t
                }
            }
            None => {
                if app.active_tab == Tab::Search {
                    "Press / to search".to_string()
                } else {
                    String::new()
                }
            }
        };
        (titles, idx, title)
    };

    let tabs = Tabs::new(tab_titles)
        .select(selected_idx)
        .style(Style::default().fg(Color::DarkGray))
        .highlight_style(Style::default().fg(Color::Red).add_modifier(Modifier::BOLD))
        .divider("│")
        .block(Block::default().borders(Borders::ALL).title(Span::styled(
            context_title,
            Style::default().fg(Color::Gray),
        )));

    frame.render_widget(tabs, area);
}

fn render_saved_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    let channels = app.cache.load_saved_channels();
    let focused = !app.saved_focus_right;

    let border_style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Channels ")
        .title_style(Style::default().fg(Color::Gray))
        .border_style(border_style);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut items: Vec<Line> = Vec::new();

    // "Saved Videos" entry
    let is_selected = app.saved_channel_idx == 0;
    items.push(Line::from(vec![
        Span::styled(
            if is_selected && focused {
                " ▶ "
            } else {
                "   "
            },
            Style::default().fg(Color::Red),
        ),
        Span::styled(
            "Saved Videos",
            if is_selected {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            },
        ),
    ]));

    // Channels
    for (i, ch) in channels.iter().enumerate() {
        let is_selected = app.saved_channel_idx == i + 1;
        items.push(Line::from(vec![
            Span::styled(
                if is_selected && focused {
                    " ▶ "
                } else {
                    "   "
                },
                Style::default().fg(Color::Red),
            ),
            Span::styled(
                ch.name.as_str(),
                if is_selected {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                },
            ),
        ]));
    }

    if channels.is_empty() {
        items.push(Line::from(""));
        items.push(Line::from(Span::styled(
            " Press S in a channel",
            Style::default().fg(Color::DarkGray),
        )));
        items.push(Line::from(Span::styled(
            " to follow it",
            Style::default().fg(Color::DarkGray),
        )));
    }

    frame.render_widget(Paragraph::new(items), inner);
}

fn render_channel_sidebar(frame: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::default().borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let info = match &app.channel_info {
        Some(info) => info,
        None => return,
    };

    // Layout: avatar at top, then stats and description
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(10), // avatar area
            Constraint::Min(5),     // info + description
        ])
        .split(inner);

    // Render avatar
    let avatar_id = info.channel_id.as_deref().unwrap_or("");
    if !avatar_id.is_empty() && app.thumbnails.has_picker() {
        // Trigger avatar download if needed
        if !app.thumbnails.states.contains_key(avatar_id) {
            if let Some(avatar_url) = info.avatar_url() {
                app.thumbnails.mark_fetching(avatar_id);
                let thumb_tx = app.thumb_tx.clone();
                let cache_dir = app.cache.thumbnail_dir.clone();
                let id = avatar_id.to_string();
                tokio::spawn(async move {
                    let path = cache_dir.join(format!("{id}.jpg"));
                    let cached_ok = path.exists()
                        && tokio::fs::metadata(&path)
                            .await
                            .map(|m| m.len() > 2048)
                            .unwrap_or(false);
                    let result = if cached_ok {
                        crate::app::ThumbnailEvent::Downloaded {
                            video_id: id.clone(),
                            path,
                        }
                    } else {
                        match reqwest::get(&avatar_url).await {
                            Ok(resp) => match resp.bytes().await {
                                Ok(bytes) => {
                                    if tokio::fs::write(&path, &bytes).await.is_ok() {
                                        crate::app::ThumbnailEvent::Downloaded {
                                            video_id: id.clone(),
                                            path,
                                        }
                                    } else {
                                        crate::app::ThumbnailEvent::Failed {
                                            video_id: id.clone(),
                                        }
                                    }
                                }
                                Err(_) => crate::app::ThumbnailEvent::Failed {
                                    video_id: id.clone(),
                                },
                            },
                            Err(_) => crate::app::ThumbnailEvent::Failed {
                                video_id: id.clone(),
                            },
                        }
                    };
                    let _ = thumb_tx.send(result).await;
                });
            }
        }

        let avatar_area = Rect::new(
            chunks[0].x + 1,
            chunks[0].y,
            chunks[0].width.saturating_sub(2),
            chunks[0].height,
        );
        app.thumbnails
            .render(avatar_id, avatar_area, frame.buffer_mut());
    }

    // Info section
    let name = info.channel.as_deref().unwrap_or("Unknown");
    let handle = info.uploader_id.as_deref().unwrap_or("");
    let subs = info
        .channel_follower_count
        .map(|c| ui::format_view_count(c).replace(" views", " subs"))
        .unwrap_or_default();

    let desc = info.description.as_deref().unwrap_or("");
    // Truncate description to fit sidebar
    let max_desc_lines = chunks[1].height.saturating_sub(4) as usize;
    let desc_lines: Vec<&str> = desc.lines().take(max_desc_lines).collect();
    let short_desc = desc_lines.join("\n");

    let mut lines = vec![Line::from(Span::styled(
        name,
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    ))];
    if !handle.is_empty() {
        lines.push(Line::from(Span::styled(
            handle,
            Style::default().fg(Color::DarkGray),
        )));
    }
    if !subs.is_empty() {
        lines.push(Line::from(Span::styled(
            subs,
            Style::default().fg(Color::Gray),
        )));
    }
    lines.push(Line::from(""));
    for line in short_desc.lines() {
        lines.push(Line::from(Span::styled(
            line,
            Style::default().fg(Color::DarkGray),
        )));
    }

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), chunks[1]);
}

fn render_video_list(frame: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title("Videos");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.loading {
        let loading = Paragraph::new("Loading...").style(Style::default().fg(Color::Yellow));
        frame.render_widget(loading, inner);
        return;
    }

    if app.videos.is_empty() {
        if app.context.is_none() && app.active_tab == Tab::Search {
            // Show welcome screen
            let history = app.cache.load_search_history();
            ui::welcome::render(frame, inner, &history, app.welcome_selected);
            return;
        }
        let msg = match app.active_tab {
            Tab::Search => "No results found",
            Tab::Saved => "No saved videos yet. Press 's' on any video to save it.",
            _ => "No videos found",
        };
        let empty = Paragraph::new(msg).style(Style::default().fg(Color::DarkGray));
        frame.render_widget(empty, inner);
        return;
    }

    let visible_count = (inner.height / ROW_HEIGHT) as usize;
    let has_thumbnails = app.thumbnails.has_picker();
    let video_count = app.videos.len();

    let scroll_offset = if app.selected_index >= visible_count {
        app.selected_index - visible_count + 1
    } else {
        0
    };

    let indices: Vec<(usize, usize)> = (scroll_offset..)
        .take(visible_count)
        .enumerate()
        .filter(|(_, idx)| *idx < video_count)
        .collect();

    for (i, video_idx) in indices {
        let y = inner.y + (i as u16) * ROW_HEIGHT;
        if y + ROW_HEIGHT > inner.y + inner.height {
            break;
        }

        let row_area = Rect::new(inner.x, y, inner.width, ROW_HEIGHT);
        let is_selected = video_idx == app.selected_index;

        render_video_row(frame, app, video_idx, row_area, is_selected, has_thumbnails);
    }
}

fn render_video_row(
    frame: &mut Frame,
    app: &mut App,
    video_idx: usize,
    area: Rect,
    is_selected: bool,
    has_thumbnails: bool,
) {
    let video = &app.videos[video_idx];
    let video_id = video.id.clone().unwrap_or_default();
    let title = video.display_title().to_string();
    let channel = video.display_channel().to_string();
    let meta_parts: Vec<String> = [
        Some(channel),
        video.view_count.map(|v| ui::format_view_count(v)),
        video.duration.map(|d| ui::format_duration(d)),
        video.display_date(),
        video
            .live_status
            .as_deref()
            .filter(|s| *s == "is_live")
            .map(|_| "LIVE".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let meta = meta_parts.join("  ·  ");

    if is_selected {
        let highlight = Block::default().style(Style::default().bg(Color::Rgb(30, 30, 40)));
        frame.render_widget(highlight, area);
    }

    let (thumb_area, text_area) = if has_thumbnails {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(THUMB_WIDTH), Constraint::Min(20)])
            .split(area);
        (Some(chunks[0]), chunks[1])
    } else {
        (None, area)
    };

    if let Some(thumb_area) = thumb_area {
        if !video_id.is_empty() {
            let thumb_inner = Rect::new(
                thumb_area.x + 1,
                thumb_area.y + 1,
                thumb_area.width.saturating_sub(2),
                thumb_area.height.saturating_sub(2),
            );
            if !app
                .thumbnails
                .render(&video_id, thumb_inner, frame.buffer_mut())
            {
                let placeholder =
                    Paragraph::new("  Loading...").style(Style::default().fg(Color::DarkGray));
                frame.render_widget(placeholder, thumb_inner);
            }
        }
    }

    let selector = if is_selected { "▶ " } else { "  " };

    let text = Paragraph::new(vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(selector, Style::default().fg(Color::Red)),
            Span::styled(
                title,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::raw("  "),
            Span::styled(meta, Style::default().fg(Color::DarkGray)),
        ]),
    ]);

    frame.render_widget(text, text_area);
}

fn render_status_bar(frame: &mut Frame, app: &App, area: Rect) {
    // Left side: keybinding hints or error
    // Right side: player toggle (Claude-style)
    let player_display = format!("▸▸ Player: {} ('p' to cycle)", app.player_mode.label());
    let player_width = UnicodeWidthStr::width(player_display.as_str()) as u16 + 1;
    let player_line = Line::from(vec![
        Span::styled("▸▸ ", Style::default().fg(Color::Magenta)),
        Span::styled("Player: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            app.player_mode.label(),
            Style::default()
                .fg(Color::Magenta)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ('p' to cycle)", Style::default().fg(Color::DarkGray)),
    ]);

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(10), Constraint::Length(player_width)])
        .split(area);

    // Left: hints or error
    let left_content = if let Some(ref err) = app.error_message {
        Line::from(Span::styled(err.as_str(), Style::default().fg(Color::Red)))
    } else if app.search_active {
        Line::from(Span::styled(
            "Enter: search  Esc: cancel",
            Style::default().fg(Color::DarkGray),
        ))
    } else if app.videos.is_empty() {
        Line::from(Span::styled(
            "Tab: tabs  /: search  ?: help  Esc: quit",
            Style::default().fg(Color::DarkGray),
        ))
    } else {
        let back = if !app.context_stack.is_empty() {
            "Esc: back  "
        } else {
            ""
        };
        Line::from(Span::styled(
            format!(
                "Pg {}  {back}j/k: nav  h/l: page  Enter: play  d: details  c: channel  /: search  ?: help",
                app.current_page
            ),
            Style::default().fg(Color::DarkGray),
        ))
    };

    frame.render_widget(Paragraph::new(left_content), chunks[0]);
    frame.render_widget(Paragraph::new(player_line), chunks[1]);
}
