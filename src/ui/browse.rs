use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};

use unicode_width::UnicodeWidthStr;

use crate::app::{App, BrowseContext, Hit, HitArea, SAVED_LISTS, Tab};
use crate::ui;
use crate::ui::theme;

/// Rows per video in the list, in lines of text: thumbnails grow and
/// shrink with the font, like the text beside them.
const ROW_HEIGHT: u16 = 8;

/// Row height and thumbnail width (in cells) for a list in `area`: a 16:9
/// thumbnail as tall as the row allows, its width worked out from the
/// terminal's character size in pixels so the picture keeps its shape.
fn list_geometry(area: Rect, font: Option<(u16, u16)>) -> (u16, u16) {
    let row_height = ROW_HEIGHT.min(area.height.max(6));
    // + 2 columns of margin on the left, 1 on the right.
    let thumb_width = (ui::picture_columns(row_height - 2, font) + 3).min(area.width / 2);
    (row_height, thumb_width)
}

const SIDEBAR_WIDTH: u16 = 38;

pub fn render(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // app bar + rule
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

fn render_header(frame: &mut Frame, app: &mut App, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    if app.search_active {
        let line = Line::from(vec![
            theme::brand(),
            Span::raw("  "),
            Span::styled(
                "Search  ",
                Style::default()
                    .fg(theme::ACCENT)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(app.search_input.clone(), theme::title()),
            Span::styled("▏", Style::default().fg(theme::ACCENT)),
        ]);
        frame.render_widget(Paragraph::new(line), rows[0]);
        let hints: Vec<Span> = [theme::hint("enter", "search"), theme::hint("esc", "cancel")]
            .into_iter()
            .flatten()
            .collect();
        frame.render_widget(
            Paragraph::new(Line::from(hints)).alignment(Alignment::Right),
            rows[0],
        );
        render_rule(frame, rows[1], None);
        return;
    }

    let in_channel = matches!(app.context, Some(BrowseContext::Channel { .. }));
    // Tab labels (with their number key, for the root tabs), which one is
    // active, and what's being shown (search terms, channel, playlist).
    let (tabs, selected, context): (Vec<(Option<usize>, String)>, usize, String) = if in_channel {
        use crate::app::ChannelTab;
        let channel_tabs = [
            ChannelTab::Videos,
            ChannelTab::Playlists,
            ChannelTab::Shorts,
        ];
        let current = match &app.context {
            Some(BrowseContext::Channel { channel_tab, .. }) => *channel_tab,
            _ => ChannelTab::Videos,
        };
        let labels = channel_tabs
            .iter()
            .map(|t| {
                (
                    None,
                    match t {
                        ChannelTab::Videos => "Videos",
                        ChannelTab::Playlists => "Playlists",
                        ChannelTab::Shorts => "Shorts",
                    }
                    .to_string(),
                )
            })
            .collect();
        let idx = channel_tabs.iter().position(|t| *t == current).unwrap_or(0);
        let name = match &app.context {
            Some(BrowseContext::Channel { name, .. }) => name.clone(),
            _ => String::new(),
        };
        (labels, idx, name)
    } else {
        let visible = Tab::visible_tabs(app.browser.is_some());
        let labels = visible
            .iter()
            .enumerate()
            .map(|(i, t)| (Some(i + 1), t.label().to_string()))
            .collect();
        let idx = visible
            .iter()
            .position(|t| *t == app.active_tab)
            .unwrap_or(0);
        let context = match &app.context {
            Some(ctx) => ctx.display_title(),
            None if app.active_tab == Tab::Search => String::new(),
            None => String::new(),
        };
        (labels, idx, context)
    };

    let mut spans = vec![theme::brand(), Span::raw("  ")];
    let mut x = UnicodeWidthStr::width(" ▶ ytty ") + 2;
    let mut underline = None;
    for (i, (number, label)) in tabs.iter().enumerate() {
        let active = i == selected;
        if let Some(n) = number {
            spans.push(Span::styled(format!("{n} "), theme::faint()));
            x += UnicodeWidthStr::width(format!("{n} ").as_str());
        }
        let style = if active {
            theme::title()
        } else {
            theme::muted()
        };
        if active {
            underline = Some((x, UnicodeWidthStr::width(label.as_str())));
        }
        let hit = if in_channel {
            Hit::ChannelTab(i)
        } else {
            Hit::Tab(i + 1)
        };
        app.hits.push(HitArea {
            area: Rect::new(
                rows[0].x + x as u16,
                rows[0].y,
                UnicodeWidthStr::width(label.as_str()) as u16,
                2,
            ),
            hit,
        });
        spans.push(Span::styled(label.clone(), style));
        spans.push(Span::raw("    "));
        x += UnicodeWidthStr::width(label.as_str()) + 4;
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), rows[0]);

    // What's shown, on the right; with Esc to go back when there's a back.
    let mut right = Vec::new();
    if !context.is_empty() {
        let room = (rows[0].width as usize).saturating_sub(x + 16);
        right.push(Span::styled(ui::truncate(&context, room), theme::muted()));
    }
    if in_channel || !app.context_stack.is_empty() {
        right.extend(theme::hint("esc", "back"));
    }
    if !right.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(right)).alignment(Alignment::Right),
            rows[0],
        );
    }
    render_rule(frame, rows[1], underline);
}

/// A thin rule across `area`, with the accent under the active tab.
fn render_rule(frame: &mut Frame, area: Rect, underline: Option<(usize, usize)>) {
    let width = area.width as usize;
    let mut spans = Vec::new();
    match underline {
        Some((start, len)) if start + len <= width => {
            spans.push(Span::styled("─".repeat(start), theme::faint()));
            spans.push(Span::styled(
                "━".repeat(len),
                Style::default().fg(theme::ACCENT),
            ));
            spans.push(Span::styled(
                "─".repeat(width - start - len),
                theme::faint(),
            ));
        }
        _ => spans.push(Span::styled("─".repeat(width), theme::faint())),
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_saved_sidebar(frame: &mut Frame, app: &mut App, area: Rect) {
    let channels = app.cache.load_saved_channels();
    let focused = !app.saved_focus_right;

    let block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(theme::faint());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let inner = Rect::new(
        inner.x + 1,
        inner.y + 1,
        inner.width.saturating_sub(2),
        inner.height.saturating_sub(1),
    );

    let heading = |label: &str| {
        Line::from(Span::styled(
            label.to_uppercase(),
            Style::default().fg(theme::DIM).add_modifier(Modifier::BOLD),
        ))
    };
    let entry = |name: &str, selected: bool| {
        let marker = if selected && focused { "▌ " } else { "  " };
        let style = match (selected, focused) {
            (true, true) => theme::title(),
            (true, false) => Style::default().fg(theme::TEXT),
            _ => theme::muted(),
        };
        let line = Line::from(vec![
            Span::styled(marker, Style::default().fg(theme::ACCENT)),
            Span::styled(
                ui::truncate(name, inner.width.saturating_sub(2) as usize),
                style,
            ),
        ]);
        if selected && focused {
            line.style(Style::default().bg(theme::SELECTED_BG))
        } else {
            line
        }
    };

    // Click targets: the saved lists are lines 1 and 2, the channels from 5.
    for i in 0..SAVED_LISTS + channels.len() {
        // Below the lists: a blank line and the "Following" heading.
        let gap = if i < SAVED_LISTS { 1 } else { 3 };
        app.hits.push(HitArea {
            area: Rect::new(inner.x, inner.y + gap + i as u16, inner.width, 1),
            hit: Hit::SavedEntry(i),
        });
    }
    let mut items: Vec<Line> = vec![
        heading("Library"),
        entry("Saved videos", app.saved_channel_idx == 0),
        entry("Saved playlists", app.saved_channel_idx == 1),
    ];
    items.push(Line::from(""));
    items.push(heading("Following"));
    for (i, ch) in channels.iter().enumerate() {
        items.push(entry(
            ch.name.as_str(),
            app.saved_channel_idx == i + SAVED_LISTS,
        ));
    }
    if channels.is_empty() {
        items.push(Line::from(Span::styled(
            "  Press S on a video",
            theme::dim(),
        )));
        items.push(Line::from(Span::styled(
            "  to follow the channel",
            theme::dim(),
        )));
    }

    frame.render_widget(Paragraph::new(items), inner);
}

fn render_channel_sidebar(frame: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(theme::faint());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let inner = Rect::new(
        inner.x + 1,
        inner.y + 1,
        inner.width.saturating_sub(2),
        inner.height.saturating_sub(1),
    );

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

    let mut lines = vec![Line::from(Span::styled(name, theme::title()))];
    if !handle.is_empty() {
        lines.push(Line::from(Span::styled(handle, theme::muted())));
    }
    if !subs.is_empty() {
        lines.push(Line::from(Span::styled(
            subs,
            Style::default().fg(theme::INFO),
        )));
    }
    lines.push(Line::from(""));
    for line in short_desc.lines() {
        lines.push(Line::from(Span::styled(line, theme::dim())));
    }

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), chunks[1]);
}

fn render_video_list(frame: &mut Frame, app: &mut App, area: Rect) {
    // A column of breathing room on the left, a row on top.
    let inner = Rect::new(
        area.x + 1,
        area.y + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(1),
    );

    if app.loading {
        render_centered(
            frame,
            inner,
            vec![Line::from(Span::styled("Loading…", theme::muted()))],
        );
        return;
    }

    if app.videos.is_empty() {
        if app.context.is_none() && app.active_tab == Tab::Search {
            // Show welcome screen
            let history = app.cache.load_search_history();
            ui::welcome::render(frame, inner, &history, app.welcome_selected);
            return;
        }
        let (msg, tip) = match app.active_tab {
            Tab::Search => ("No results", "Try other words — press / to search"),
            Tab::Saved if app.saved_channel_idx == 1 => (
                "No saved playlists yet",
                "Press s on a playlist to save it — find some with / and :playlists",
            ),
            Tab::Saved => ("No saved videos yet", "Press s on any video to save it"),
            Tab::Feed => (
                "Nothing here yet",
                "Press S on a video to follow its channel",
            ),
            _ => ("Nothing here yet", ""),
        };
        let mut lines = vec![Line::from(Span::styled(msg, theme::text()))];
        if !tip.is_empty() {
            lines.push(Line::from(Span::styled(tip, theme::dim())));
        }
        render_centered(frame, inner, lines);
        return;
    }

    let (row_height, thumb_width) = list_geometry(inner, app.thumbnails.font_size());
    let visible_count = (inner.height / row_height) as usize;
    let has_thumbnails = app.thumbnails.has_picker();
    let video_count = app.videos.len();

    // Scroll only when the selection would leave the screen, and remember
    // where the list is scrolled to: moving back up then walks to the top
    // of the screen before the list moves.
    let visible_count = visible_count.max(1);
    let mut scroll_offset = app.list_scroll.min(app.selected_index);
    if app.selected_index >= scroll_offset + visible_count {
        scroll_offset = app.selected_index + 1 - visible_count;
    }
    app.list_scroll = scroll_offset;

    let indices: Vec<(usize, usize)> = (scroll_offset..)
        .take(visible_count)
        .enumerate()
        .filter(|(_, idx)| *idx < video_count)
        .collect();

    for (i, video_idx) in indices {
        let y = inner.y + (i as u16) * row_height;
        if y + row_height > inner.y + inner.height {
            break;
        }

        let row_area = Rect::new(inner.x, y, inner.width, row_height);
        app.hits.push(HitArea {
            area: row_area,
            hit: Hit::Row(video_idx),
        });
        let is_selected = video_idx == app.selected_index;

        render_video_row(
            frame,
            app,
            video_idx,
            row_area,
            is_selected,
            has_thumbnails.then_some(thumb_width),
        );
    }
}

fn render_video_row(
    frame: &mut Frame,
    app: &mut App,
    video_idx: usize,
    area: Rect,
    is_selected: bool,
    thumb_width: Option<u16>,
) {
    let video = &app.videos[video_idx];
    let video_id = video.id.clone().unwrap_or_default();
    let title = video.display_title().to_string();
    let channel = video.display_channel().to_string();
    let live = video.live_status.as_deref() == Some("is_live");
    let duration = video.duration.map(ui::format_duration);
    let meta_parts: Vec<String> = [
        Some(channel),
        video.view_count.map(ui::format_view_count),
        video.display_date(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let meta = meta_parts.join("  ·  ");

    if is_selected {
        frame.render_widget(
            Block::default().style(Style::default().bg(theme::SELECTED_BG)),
            area,
        );
        // A red bar down the left edge marks the selection.
        let bar: Vec<Line> = (0..area.height)
            .map(|_| Line::from(Span::styled("▌", Style::default().fg(theme::ACCENT))))
            .collect();
        frame.render_widget(
            Paragraph::new(bar),
            Rect::new(area.x, area.y, 1, area.height),
        );
    }

    let (thumb_area, text_area) = if let Some(thumb_width) = thumb_width {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(thumb_width), Constraint::Min(20)])
            .split(area);
        (Some(chunks[0]), chunks[1])
    } else {
        (
            None,
            Rect::new(
                area.x + 2,
                area.y,
                area.width.saturating_sub(2),
                area.height,
            ),
        )
    };

    if let Some(thumb_area) = thumb_area {
        if !video_id.is_empty() {
            let thumb_inner = Rect::new(
                thumb_area.x + 2,
                thumb_area.y + 1,
                thumb_area.width.saturating_sub(3),
                thumb_area.height.saturating_sub(2),
            );
            if !app
                .thumbnails
                .render(&video_id, thumb_inner, frame.buffer_mut())
            {
                frame.render_widget(
                    Paragraph::new(Span::styled("…", theme::faint())).alignment(Alignment::Center),
                    Rect::new(
                        thumb_inner.x,
                        thumb_inner.y + thumb_inner.height / 2,
                        thumb_inner.width,
                        1,
                    ),
                );
            }
        }
    }

    let width = text_area.width.saturating_sub(2) as usize;
    let title_style = if is_selected {
        theme::title()
    } else {
        Style::default()
            .fg(theme::TEXT)
            .add_modifier(Modifier::BOLD)
    };
    let mut badges = Vec::new();
    if live {
        badges.push(theme::badge("LIVE", Color::White, theme::ACCENT));
        badges.push(Span::raw(" "));
    } else if let Some(d) = duration {
        badges.push(theme::badge(&d, theme::TEXT, theme::FAINT));
        badges.push(Span::raw(" "));
    }
    let badge_width: usize = badges
        .iter()
        .map(|b| UnicodeWidthStr::width(b.content.as_ref()))
        .sum();
    let mut meta_line = badges;
    meta_line.push(Span::styled(
        ui::truncate(&meta, width.saturating_sub(badge_width)),
        theme::muted(),
    ));

    // Title (on two lines if it's long) and details, centered in the row's
    // height.
    let mut lines: Vec<Line> = ui::wrap(&title, width, 2)
        .into_iter()
        .map(|line| Line::styled(line, title_style))
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(meta_line));
    let text_top = area.height.saturating_sub(lines.len() as u16) / 2;
    let text = Paragraph::new(lines);

    frame.render_widget(
        text,
        Rect::new(
            text_area.x + 1,
            text_area.y + text_top,
            text_area.width.saturating_sub(1),
            text_area.height.saturating_sub(text_top),
        ),
    );
}

/// Lines centered in `area`, both ways.
fn render_centered(frame: &mut Frame, area: Rect, lines: Vec<Line>) {
    let height = lines.len() as u16;
    let y = area.y + area.height.saturating_sub(height) / 3;
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center),
        Rect::new(area.x, y, area.width, height.min(area.height)),
    );
}

fn render_status_bar(frame: &mut Frame, app: &App, area: Rect) {
    // Right: page, and which player plays videos (p switches).
    let mut right = Vec::new();
    right.extend(theme::downloads(&app.downloads));
    if !app.videos.is_empty() && !app.search_active {
        right.push(Span::styled(
            format!("page {}  ", app.current_page),
            theme::dim(),
        ));
    }
    right.push(Span::styled(
        format!(" ▶ {} ", app.player_mode.label()),
        Style::default().fg(theme::TEXT).bg(theme::FAINT),
    ));
    right.extend(theme::hint("p", "switch"));
    let right_width: usize = right
        .iter()
        .map(|s| UnicodeWidthStr::width(s.content.as_ref()))
        .sum();

    let left: Vec<Span> = if let Some(message) =
        theme::status_message(app.error_message.as_deref(), app.notice.as_deref())
    {
        // Clear of what's on the right.
        let room = (area.width as usize).saturating_sub(right_width + 1);
        vec![Span::styled(
            ui::truncate(&message.content, room),
            message.style,
        )]
    } else {
        let hints: Vec<(&str, &str)> = if app.search_active {
            vec![("enter", "search"), ("esc", "cancel")]
        } else if app.videos.is_empty() {
            vec![
                ("/", "search"),
                ("tab", "tabs"),
                ("?", "help"),
                ("esc", "quit"),
            ]
        } else {
            let playlist = app
                .videos
                .get(app.selected_index)
                .is_some_and(|v| v.is_playlist());
            let mut hints = vec![
                ("enter", if playlist { "open" } else { "play" }),
                ("s", app.save_hint()),
                ("e", "queue"),
                ("a", "play all"),
                ("j k", "move"),
                ("h l", "page"),
                ("d", "details"),
                ("D", "download"),
                ("A", "mp3"),
                ("c", "channel"),
                ("/", "search"),
                ("?", "help"),
            ];
            // Early in the list, so it still shows in a narrow window.
            if let Some(label) = app.follow_hint() {
                hints.insert(2, ("S", label));
            }
            hints
        };
        let room = (area.width as usize).saturating_sub(right_width + 1);
        let mut spans = Vec::new();
        let mut used = 0;
        for (key, label) in hints {
            let pair = theme::hint(key, label);
            let w: usize = pair
                .iter()
                .map(|s| UnicodeWidthStr::width(s.content.as_ref()))
                .sum();
            if used + w > room {
                break;
            }
            used += w;
            spans.extend(pair);
        }
        spans
    };

    frame.render_widget(Paragraph::new(Line::from(left)), area);
    frame.render_widget(
        Paragraph::new(Line::from(right)).alignment(Alignment::Right),
        area,
    );
}
