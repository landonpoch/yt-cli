use std::time::Duration;

use color_eyre::eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::DefaultTerminal;
use ratatui_image::picker::Picker;
use tokio::sync::mpsc;

use crate::data::cache::Cache;
use crate::data::models::{ChannelInfo, VideoDetail, VideoEntry};
use crate::data::ytdlp;
use crate::download::{self, Download, DownloadEvent, Kind, Progress};
use crate::event::DataResult;
use crate::lineup::Lineup;
use crate::playback::{NowPlaying, QueueItem};
use crate::player;
use crate::ui;
use crate::ui::thumbnails::ThumbnailManager;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PlayerMode {
    /// Plays inside the TUI (the tplay library).
    Terminal,
    Mpv,
    Vlc,
}

impl PlayerMode {
    pub fn label(&self) -> &str {
        match self {
            PlayerMode::Terminal => "terminal",
            PlayerMode::Mpv => "mpv",
            PlayerMode::Vlc => "vlc",
        }
    }

    pub fn next(&self, available: &[PlayerMode]) -> Self {
        let idx = available.iter().position(|p| p == self).unwrap_or(0);
        available[(idx + 1) % available.len()]
    }

    pub fn is_gui(&self) -> bool {
        matches!(self, PlayerMode::Mpv | PlayerMode::Vlc)
    }
}

/// What's under a screen position, recorded while drawing so mouse clicks
/// can be matched to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// A root tab, by position (1-based, as its number key).
    Tab(usize),
    /// A channel's tab: 0 videos, 1 playlists, 2 shorts.
    ChannelTab(usize),
    /// A video in the list, by index.
    Row(usize),
    /// An entry of the Saved tab's sidebar (0: saved videos, then channels).
    SavedEntry(usize),
    /// The player's progress bar.
    Progress,
    /// The video itself.
    Video,
}

pub struct HitArea {
    pub area: ratatui::layout::Rect,
    pub hit: Hit,
}

pub enum ThumbnailEvent {
    Downloaded {
        video_id: String,
        path: std::path::PathBuf,
    },
    Failed {
        video_id: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Browse,
    Detail,
    /// A video playing in the TUI.
    Player,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Search,
    Feed,
    Saved,
    Trending,
    Subscriptions,
    History,
    Liked,
}

impl Tab {
    pub fn visible_tabs(has_auth: bool) -> Vec<Tab> {
        let mut tabs = vec![Tab::Search, Tab::Feed, Tab::Saved, Tab::Trending];
        if has_auth {
            tabs.extend_from_slice(&[Tab::Subscriptions, Tab::History, Tab::Liked]);
        }
        tabs
    }

    pub fn label(&self) -> &str {
        match self {
            Tab::Search => "Search",
            Tab::Feed => "Feed",
            Tab::Saved => "Saved",
            Tab::Trending => "Trending",
            Tab::Subscriptions => "Subscriptions",
            Tab::History => "History",
            Tab::Liked => "Liked",
        }
    }

    pub fn feed_url(&self) -> Option<&str> {
        match self {
            // Trending has no page of its own; see `ytdlp::fetch_trending`.
            Tab::Search | Tab::Feed | Tab::Saved | Tab::Trending => None,
            Tab::Subscriptions => Some("https://www.youtube.com/feed/subscriptions"),
            Tab::History => Some("https://www.youtube.com/feed/history"),
            Tab::Liked => Some("https://www.youtube.com/playlist?list=LL"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChannelTab {
    Videos,
    Playlists,
    Shorts,
}

impl ChannelTab {
    pub fn url_path(&self) -> &str {
        match self {
            ChannelTab::Videos => "/videos",
            ChannelTab::Playlists => "/playlists",
            ChannelTab::Shorts => "/shorts",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            ChannelTab::Videos => ChannelTab::Playlists,
            ChannelTab::Playlists => ChannelTab::Shorts,
            ChannelTab::Shorts => ChannelTab::Videos,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            ChannelTab::Videos => ChannelTab::Shorts,
            ChannelTab::Playlists => ChannelTab::Videos,
            ChannelTab::Shorts => ChannelTab::Playlists,
        }
    }
}

#[derive(Clone)]
pub enum BrowseContext {
    Search {
        query: String,
    },
    Feed {
        tab: Tab,
    },
    Channel {
        name: String,
        url: String,
        channel_tab: ChannelTab,
    },
}

impl BrowseContext {
    pub fn display_title(&self) -> String {
        match self {
            BrowseContext::Search { query } => format!("Results for: {query}"),
            BrowseContext::Feed { tab } => tab.label().to_string(),
            BrowseContext::Channel {
                name, channel_tab, ..
            } => {
                let tabs = ["Videos", "Playlists", "Shorts"];
                let active = match channel_tab {
                    ChannelTab::Videos => 0,
                    ChannelTab::Playlists => 1,
                    ChannelTab::Shorts => 2,
                };
                let tab_str: Vec<String> = tabs
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        if i == active {
                            format!("*{t}")
                        } else {
                            t.to_string()
                        }
                    })
                    .collect();
                format!("{name}  [{}]  ('t' to switch)", tab_str.join(" | "))
            }
        }
    }
}

/// Sends the results of one load.
struct LoadSender {
    id: u64,
    tx: mpsc::Sender<(u64, DataResult)>,
}

impl LoadSender {
    async fn send(&self, result: DataResult) {
        let _ = self.tx.send((self.id, result)).await;
    }
}

/// The lists above the followed channels in the Saved tab: "Saved videos" and
/// "Saved playlists".
pub const SAVED_LISTS: usize = 2;

pub struct App {
    pub videos: Vec<VideoEntry>,
    pub selected_index: usize,
    /// First video shown in the list (the list scrolls only to keep the
    /// selection on screen).
    pub list_scroll: usize,
    pub search_input: String,
    pub search_active: bool,
    pub loading: bool,
    pub error_message: Option<String>,
    /// A confirmation shown in the status bar until the next key.
    pub notice: Option<String>,
    pub results_per_page: usize,
    pub current_page: usize,
    pub active_tab: Tab,
    pub context: Option<BrowseContext>,
    pub context_stack: Vec<(BrowseContext, Vec<VideoEntry>, usize, usize)>,
    /// Saved state per tab: (videos, selected_index, page, context)
    saved_tab_state:
        std::collections::HashMap<u8, (Vec<VideoEntry>, usize, usize, Option<BrowseContext>)>,
    pub screen: Screen,
    pub channel_info: Option<ChannelInfo>,
    pub detail: Option<VideoDetail>,
    pub detail_scroll: u16,
    pub welcome_selected: usize,
    /// Selected in the Saved tab's sidebar: 0 for saved videos, 1 for saved
    /// playlists, then the followed channels.
    pub saved_channel_idx: usize,
    pub saved_focus_right: bool,
    pub thumbnails: ThumbnailManager,
    pub player_mode: PlayerMode,
    pub available_players: Vec<PlayerMode>,
    pub show_help: bool,
    pub show_quit_confirm: bool,
    pub browser: Option<String>,
    pub config: crate::config::Config,
    /// The video playing in the TUI, and its queue.
    pub now_playing: Option<NowPlaying>,
    /// What plays after it: the queue, and the playlist.
    pub lineup: Lineup,
    /// The queue popup, and the video selected in it.
    pub show_queue: bool,
    pub queue_selected: usize,
    /// Clickable areas of the last frame drawn.
    pub hits: Vec<HitArea>,
    /// The last click (when, and on what), to tell double clicks.
    last_click: Option<(std::time::Instant, Hit)>,
    /// Dragging along the progress bar: where it would seek to.
    pub drag_seek: Option<f64>,
    /// The player's key help is open (drawn over the video).
    pub player_help: bool,
    /// Where to go back to when playback ends.
    return_screen: Screen,
    /// Clear and repaint the whole screen on the next draw (layout change).
    repaint: bool,
    running: bool,
    data_tx: mpsc::Sender<(u64, DataResult)>,
    data_rx: mpsc::Receiver<(u64, DataResult)>,
    /// The load whose results are wanted; those of older ones are dropped.
    load_id: u64,
    pub thumb_tx: mpsc::Sender<ThumbnailEvent>,
    thumb_rx: mpsc::Receiver<ThumbnailEvent>,
    /// The downloads running now, oldest first.
    pub downloads: Vec<Download>,
    download_tx: mpsc::Sender<DownloadEvent>,
    download_rx: mpsc::Receiver<DownloadEvent>,
    pub cache: Cache,
}

impl App {
    pub fn new(
        results_per_page: usize,
        picker: Option<Picker>,
        browser: Option<String>,
        available_players: Vec<PlayerMode>,
        config: crate::config::Config,
    ) -> Result<Self> {
        let (data_tx, data_rx) = mpsc::channel(16);
        let (thumb_tx, thumb_rx) = mpsc::channel(64);
        let (download_tx, download_rx) = mpsc::channel(64);
        let cache = Cache::new()?;
        Ok(Self {
            videos: Vec::new(),
            selected_index: 0,
            list_scroll: 0,
            search_input: String::new(),
            search_active: false,
            loading: false,
            error_message: None,
            notice: None,
            results_per_page,
            current_page: 1,
            active_tab: Tab::Search,
            context: None,
            context_stack: Vec::new(),
            saved_tab_state: std::collections::HashMap::new(),
            screen: Screen::Browse,
            channel_info: None,
            detail: None,
            detail_scroll: 0,
            welcome_selected: 0,
            saved_channel_idx: 0,
            saved_focus_right: false,
            thumbnails: ThumbnailManager::with_picker(picker),
            player_mode: available_players[0],
            available_players,
            show_help: false,
            show_quit_confirm: false,
            browser,
            config,
            now_playing: None,
            lineup: Lineup::default(),
            show_queue: false,
            queue_selected: 0,
            hits: Vec::new(),
            last_click: None,
            drag_seek: None,
            player_help: false,
            return_screen: Screen::Browse,
            repaint: false,
            running: true,
            data_tx,
            data_rx,
            load_id: 0,
            thumb_tx,
            thumb_rx,
            downloads: Vec::new(),
            download_tx,
            download_rx,
            cache,
        })
    }

    pub async fn run(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        // Waiting for a key. Kept until it's done: dropping it when something
        // else comes in first would lose the key it reads.
        let mut input = None;
        while self.running {
            self.update_player(terminal)?;
            if self.screen != Screen::Player {
                self.trigger_thumbnail_loads();
            }

            // While a video plays, tplay writes to the terminal too: hold its
            // output lock while drawing so the two never interleave.
            let output_lock = self.now_playing.as_ref().map(|np| np.output_lock());
            {
                let _guard = output_lock
                    .as_ref()
                    .map(|lock| lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
                if self.repaint {
                    clear_screen(terminal)?;
                }
                // Recorded afresh by this frame's drawing.
                self.hits.clear();
                terminal.draw(|frame| {
                    let area = frame.area();
                    let mini = self.mini_areas(area);
                    let main = mini.map_or(area, |m| m.main);
                    match self.screen {
                        Screen::Browse => ui::browse::render(frame, self, main),
                        Screen::Detail => ui::detail::render(frame, self, main),
                        Screen::Player => ui::player::render(frame, self, area),
                    }
                    if let Some(mini) = mini {
                        ui::mini::render(frame, self, &mini);
                    }
                    if self.show_help {
                        ui::help::render(frame, area, mini.is_some());
                    }
                    if self.show_queue {
                        ui::queue::render(frame, self, area);
                    }
                    if self.show_quit_confirm {
                        ui::confirm::render(frame, area, self.downloads.len());
                    }
                })?;
            }
            // Popups that closed are off the screen now: give the video its
            // cells back.
            let overlays = self.video_overlays(terminal)?;
            if let Some(np) = self.now_playing.as_mut() {
                if self.repaint {
                    // The screen was cleared: the video draws in full again.
                    np.redraw();
                }
                if np.overlays() != overlays {
                    np.set_overlays(overlays);
                }
            }
            self.repaint = false;

            let waiting = input.get_or_insert_with(|| {
                tokio::task::spawn_blocking(|| {
                    event::poll(Duration::from_millis(50))
                        .ok()
                        .filter(|&ready| ready)
                        .and_then(|_| event::read().ok())
                })
            });
            tokio::select! {
                event = waiting => {
                    input = None;
                    if let Ok(Some(ev)) = event {
                        self.handle_event(ev, terminal).await?;
                    }
                }
                Some((id, result)) = self.data_rx.recv() => {
                    if id == self.load_id {
                        self.handle_data_result(result);
                    }
                }
                Some(thumb_event) = self.thumb_rx.recv() => {
                    self.handle_thumbnail_event(thumb_event);
                }
                Some(event) = self.download_rx.recv() => {
                    self.handle_download_event(event);
                }
            }
        }

        Ok(())
    }

    async fn handle_event(&mut self, event: Event, terminal: &mut DefaultTerminal) -> Result<()> {
        if let Event::Mouse(mouse) = event {
            return self.handle_mouse(mouse, terminal).await;
        }
        if let Event::Resize(..) = event {
            // The font may have changed size: thumbnails are re-encoded for it.
            if self.thumbnails.refresh_font_size() {
                self.repaint = true;
            }
            return Ok(());
        }
        if let Event::Key(key) = event {
            if key.kind != KeyEventKind::Press {
                return Ok(());
            }
            if self.show_queue && !self.show_quit_confirm {
                if key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.show_queue = false;
                } else {
                    return self.handle_queue_input(key.code, terminal);
                }
            }
            if self.screen == Screen::Player && !self.show_quit_confirm {
                return self.handle_player_input(key);
            }
            // Quit confirmation takes priority
            if self.show_quit_confirm {
                match key.code {
                    KeyCode::Enter => {
                        self.stop_playback();
                        self.running = false;
                    }
                    _ => self.show_quit_confirm = false,
                }
                return Ok(());
            }
            // Help overlay
            if self.show_help {
                self.show_help = false;
                return Ok(());
            }
            let typing = self.screen == Screen::Browse && self.search_active;
            if !typing && key.modifiers.difference(KeyModifiers::SHIFT).is_empty() {
                if key.code == KeyCode::Char('Q') {
                    self.open_queue();
                    return Ok(());
                }
                if self.handle_mini_input(key.code) {
                    return Ok(());
                }
            }
            match self.screen {
                Screen::Browse => {
                    if self.search_active {
                        self.handle_search_input(key.code);
                    } else {
                        self.handle_normal_input(key.code, key.modifiers, terminal)
                            .await?;
                    }
                }
                Screen::Detail => {
                    self.handle_detail_input(key.code, key.modifiers, terminal)
                        .await?;
                }
                // Handled above, before quit confirmation and help.
                Screen::Player => {}
            }
        }
        Ok(())
    }

    fn request_quit(&mut self) {
        self.show_quit_confirm = true;
    }

    fn go_back(&mut self) {
        // Navigate back through: detail → channel stack → quit
        if self.screen == Screen::Detail {
            self.cancel_load();
            self.screen = Screen::Browse;
            self.detail = None;
            self.detail_scroll = 0;
        } else if !self.context_stack.is_empty() {
            self.pop_context();
            // Clear channel info if we're no longer in a channel
            if !matches!(self.context, Some(BrowseContext::Channel { .. })) {
                self.channel_info = None;
            }
        } else {
            self.request_quit();
        }
    }

    fn handle_search_input(&mut self, key: KeyCode) {
        match key {
            KeyCode::Enter => {
                self.search_active = false;
                if !self.search_input.is_empty() {
                    self.cache.add_search_history(&self.search_input);
                    // If in a channel, search within that channel
                    if let Some(BrowseContext::Channel {
                        ref url, ref name, ..
                    }) = self.context.clone()
                    {
                        let base_url = url
                            .split("/videos")
                            .next()
                            .or_else(|| url.split("/playlists").next())
                            .or_else(|| url.split("/shorts").next())
                            .or_else(|| url.split("/search").next())
                            .unwrap_or(&url);
                        let search_url = format!(
                            "{base_url}/search?query={}",
                            self.search_input.replace(' ', "+")
                        );
                        // Push current state so Esc goes back
                        self.context_stack.push((
                            BrowseContext::Channel {
                                name: name.clone(),
                                url: url.clone(),
                                channel_tab: ChannelTab::Videos,
                            },
                            self.videos.clone(),
                            self.selected_index,
                            self.current_page,
                        ));
                        self.current_page = 1;
                        self.context = Some(BrowseContext::Channel {
                            name: format!("{name} — \"{}\"", self.search_input),
                            url: search_url,
                            channel_tab: ChannelTab::Videos,
                        });
                        self.trigger_fetch();
                    } else {
                        self.active_tab = Tab::Search;
                        self.current_page = 1;
                        self.context = Some(BrowseContext::Search {
                            query: self.search_input.clone(),
                        });
                        self.context_stack.clear();
                        self.trigger_fetch();
                    }
                }
            }
            KeyCode::Esc => {
                self.search_active = false;
            }
            KeyCode::Backspace => {
                self.search_input.pop();
            }
            KeyCode::Char(c) => {
                self.search_input.push(c);
            }
            _ => {}
        }
    }

    fn is_welcome_screen(&self) -> bool {
        self.context.is_none()
            && self.active_tab == Tab::Search
            && self.videos.is_empty()
            && !self.loading
    }

    async fn handle_normal_input(
        &mut self,
        key: KeyCode,
        modifiers: KeyModifiers,
        terminal: &mut DefaultTerminal,
    ) -> Result<()> {
        self.error_message = None;
        self.notice = None;

        // Saved tab sidebar navigation — only when still on the saved feed, not after entering a channel
        let on_saved_feed = self.active_tab == Tab::Saved
            && matches!(self.context, Some(BrowseContext::Feed { .. }) | None);
        if on_saved_feed {
            match key {
                KeyCode::Char('q') => {
                    self.request_quit();
                    return Ok(());
                }
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    self.request_quit();
                    return Ok(());
                }
                KeyCode::Char('/') => {
                    self.search_active = true;
                    self.search_input.clear();
                    return Ok(());
                }
                KeyCode::Char('?') => {
                    self.show_help = true;
                    return Ok(());
                }
                KeyCode::Char('p') => {
                    self.player_mode = self.player_mode.next(&self.available_players);
                    return Ok(());
                }
                _ => {}
            }

            if !self.saved_focus_right {
                // Left sidebar focused
                let channels = self.cache.load_saved_channels();
                let total = channels.len() + SAVED_LISTS;
                match key {
                    KeyCode::Char('j') | KeyCode::Down => {
                        self.saved_channel_idx =
                            (self.saved_channel_idx + 1).min(total.saturating_sub(1));
                        self.load_saved_selection();
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        self.saved_channel_idx = self.saved_channel_idx.saturating_sub(1);
                        self.load_saved_selection();
                    }
                    KeyCode::Char('l') | KeyCode::Right => {
                        // Shift focus to video list
                        self.saved_focus_right = true;
                        self.selected_index = 0;
                    }
                    KeyCode::Enter => {
                        // Navigate into channel fully (with Videos/Playlists/Shorts tabs)
                        if self.saved_channel_idx < SAVED_LISTS {
                            // A saved list — just focus the right pane
                            self.saved_focus_right = true;
                            self.selected_index = 0;
                        } else if let Some(ch) = self.selected_saved_channel() {
                            let name = ch.name.clone();
                            let url = ch.url.clone();
                            // Push saved tab state so Esc returns here
                            if let Some(ctx) = self.context.clone() {
                                self.context_stack.push((
                                    ctx,
                                    self.videos.clone(),
                                    self.selected_index,
                                    self.current_page,
                                ));
                            }
                            self.current_page = 1;
                            self.context = Some(BrowseContext::Channel {
                                name,
                                url,
                                channel_tab: ChannelTab::Videos,
                            });
                            self.saved_focus_right = false;
                            self.trigger_fetch();
                        }
                    }
                    KeyCode::Char('x') | KeyCode::Char('d') => {
                        // Unfollow the channel; the saved lists stay.
                        if let Some(ch) = self.selected_saved_channel() {
                            self.cache.unsave_channel(&ch.url);
                            self.forget_loaded_feed();
                            let total = self.cache.load_saved_channels().len() + SAVED_LISTS;
                            self.saved_channel_idx = self.saved_channel_idx.min(total - 1);
                            self.load_saved_selection();
                            self.notice = Some(format!("Unfollowed {}", ch.name));
                        }
                    }
                    KeyCode::Tab => self.next_tab(),
                    KeyCode::BackTab => self.prev_tab(),
                    KeyCode::Esc => self.go_back(),
                    KeyCode::Char(ch @ '1'..='9') => {
                        let idx = (ch as usize) - ('1' as usize);
                        let tabs = Tab::visible_tabs(self.browser.is_some());
                        if let Some(&tab) = tabs.get(idx) {
                            self.switch_tab(tab);
                        }
                    }
                    _ => {}
                }
                return Ok(());
            } else {
                // Right pane focused on saved feed
                match key {
                    KeyCode::Esc => {
                        self.saved_focus_right = false;
                        return Ok(());
                    }
                    KeyCode::Char('h') | KeyCode::Left => {
                        // Page back, or return to sidebar if on page 1
                        if self.saved_channel_idx >= SAVED_LISTS && self.current_page > 1 {
                            self.page_saved_channel(-1);
                        } else {
                            self.saved_focus_right = false;
                        }
                        return Ok(());
                    }
                    KeyCode::Char('l') | KeyCode::Right => {
                        if self.saved_channel_idx >= SAVED_LISTS {
                            self.page_saved_channel(1);
                        }
                        return Ok(());
                    }
                    _ => {
                        // Fall through to normal input for video list navigation
                    }
                }
            }
        }

        match key {
            KeyCode::Char('q') => {
                self.request_quit();
            }
            KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                self.request_quit();
            }
            KeyCode::Esc => {
                self.go_back();
            }
            KeyCode::Char('/') => {
                self.search_active = true;
                self.search_input.clear();
            }
            KeyCode::Char('e') => self.enqueue_selected(false),
            KeyCode::Char('E') => self.enqueue_selected(true),
            KeyCode::Char(key @ ('D' | 'A')) => match self.selected_item() {
                Some(item) => self.download(item, download_kind(key)),
                None => {
                    if !self.videos.is_empty() {
                        self.error_message =
                            Some("Only videos can be downloaded; open this first".to_string());
                    }
                }
            },
            KeyCode::Char('j') | KeyCode::Down => {
                if self.is_welcome_screen() {
                    let history_len = self.cache.load_search_history().len();
                    if history_len > 0 {
                        self.welcome_selected = (self.welcome_selected + 1).min(history_len - 1);
                    }
                } else if !self.videos.is_empty() {
                    self.selected_index = (self.selected_index + 1).min(self.videos.len() - 1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if self.is_welcome_screen() {
                    self.welcome_selected = self.welcome_selected.saturating_sub(1);
                } else if self.selected_index > 0 {
                    self.selected_index -= 1;
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                self.next_page();
            }
            KeyCode::Char('h') | KeyCode::Left => {
                self.prev_page();
            }
            KeyCode::Char('c') => {
                self.browse_channel();
            }
            KeyCode::Char('p') => {
                self.player_mode = self.player_mode.next(&self.available_players);
            }
            KeyCode::Tab => {
                if matches!(self.context, Some(BrowseContext::Channel { .. })) {
                    self.cycle_channel_tab();
                } else {
                    self.next_tab();
                }
            }
            KeyCode::BackTab => {
                if matches!(self.context, Some(BrowseContext::Channel { .. })) {
                    self.cycle_channel_tab_prev();
                } else {
                    self.prev_tab();
                }
            }
            KeyCode::Char(ch @ '1'..='9') => {
                let idx = (ch as usize) - ('1' as usize);
                if matches!(self.context, Some(BrowseContext::Channel { .. })) {
                    let channel_tabs = [
                        ChannelTab::Videos,
                        ChannelTab::Playlists,
                        ChannelTab::Shorts,
                    ];
                    if let Some(&tab) = channel_tabs.get(idx) {
                        self.set_channel_tab(tab);
                    }
                } else {
                    let tabs = Tab::visible_tabs(self.browser.is_some());
                    if let Some(&tab) = tabs.get(idx) {
                        self.switch_tab(tab);
                    }
                }
            }
            KeyCode::Char('a') => {
                self.play_all(terminal).await?;
            }
            KeyCode::Char('d') => {
                self.open_detail();
            }
            KeyCode::Char('s') => {
                self.toggle_save();
            }
            KeyCode::Char('S') => {
                self.toggle_save_channel();
            }
            KeyCode::Char('y') => {
                self.copy_url();
            }
            KeyCode::Char('?') => {
                self.show_help = true;
            }
            KeyCode::Enter => {
                if self.is_welcome_screen() {
                    let history = self.cache.load_search_history();
                    if let Some(query) = history.get(self.welcome_selected) {
                        self.search_input = query.clone();
                        self.active_tab = Tab::Search;
                        self.current_page = 1;
                        self.context = Some(BrowseContext::Search {
                            query: self.search_input.clone(),
                        });
                        self.trigger_fetch();
                    }
                    return Ok(());
                }
                if !self.videos.is_empty() {
                    let video = &self.videos[self.selected_index];
                    if video.is_playlist() {
                        self.browse_playlist();
                    } else if video.is_channel() {
                        self.browse_channel_from_entry();
                    } else {
                        self.play_selected(terminal).await?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn handle_detail_input(
        &mut self,
        key: KeyCode,
        modifiers: KeyModifiers,
        terminal: &mut DefaultTerminal,
    ) -> Result<()> {
        self.error_message = None;
        self.notice = None;

        match key {
            KeyCode::Esc | KeyCode::Backspace => {
                self.go_back();
            }
            KeyCode::Char('q') => {
                self.request_quit();
            }
            KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                self.request_quit();
            }
            KeyCode::Char('j') | KeyCode::Down => {
                self.detail_scroll = self.detail_scroll.saturating_add(1);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.detail_scroll = self.detail_scroll.saturating_sub(1);
            }
            KeyCode::Char('c') => {
                // Browse channel from detail
                if let Some(ref detail) = self.detail {
                    if let Some(ref url) = detail.channel_url {
                        let channel_name = detail.channel.clone().unwrap_or_default();
                        let channel_url = url.clone();
                        self.screen = Screen::Browse;
                        self.detail = None;
                        self.detail_scroll = 0;

                        if let Some(ctx) = self.context.clone() {
                            self.context_stack.push((
                                ctx,
                                self.videos.clone(),
                                self.selected_index,
                                self.current_page,
                            ));
                        }
                        self.current_page = 1;
                        self.context = Some(BrowseContext::Channel {
                            name: channel_name,
                            url: channel_url,
                            channel_tab: ChannelTab::Videos,
                        });
                        self.trigger_fetch();
                    }
                }
            }
            KeyCode::Char('e') => self.enqueue_detail(false),
            KeyCode::Char('E') => self.enqueue_detail(true),
            KeyCode::Char(key @ ('D' | 'A')) => {
                if let Some(item) = self.detail_item() {
                    self.download(item, download_kind(key));
                }
            }
            KeyCode::Char('s') => {
                self.toggle_save();
            }
            KeyCode::Char('S') => {
                self.toggle_save_channel();
            }
            KeyCode::Char('y') => {
                self.copy_url_detail();
            }
            KeyCode::Char('?') => {
                self.show_help = true;
            }
            KeyCode::Enter => {
                self.play_from_detail(terminal).await?;
            }
            _ => {}
        }
        Ok(())
    }

    fn switch_tab(&mut self, tab: Tab) {
        if tab == self.active_tab && self.context_stack.is_empty() {
            return;
        }

        self.cancel_load();

        // Save current tab state
        let old_key = self.active_tab as u8;
        self.saved_tab_state.insert(
            old_key,
            (
                std::mem::take(&mut self.videos),
                self.selected_index,
                self.current_page,
                self.context.take(),
            ),
        );

        self.active_tab = tab;
        self.context_stack.clear();
        self.thumbnails.clear_all();

        // Restore saved state for the new tab if available
        let new_key = tab as u8;
        if let Some((videos, selected, page, context)) = self.saved_tab_state.remove(&new_key) {
            if !videos.is_empty() {
                self.videos = videos;
                self.selected_index = selected;
                self.current_page = page;
                self.context = context;
                return;
            }
        }

        // No saved state — start fresh
        self.current_page = 1;
        self.selected_index = 0;

        match tab {
            Tab::Search => {
                if self.search_input.is_empty() {
                    self.context = None;
                    self.videos.clear();
                } else {
                    self.context = Some(BrowseContext::Search {
                        query: self.search_input.clone(),
                    });
                    self.trigger_fetch();
                }
            }
            Tab::Feed => {
                // Aggregated recent feed from all followed channels
                self.context = Some(BrowseContext::Feed { tab });
                let channels = self.cache.load_saved_channels();
                if channels.is_empty() {
                    self.videos.clear();
                } else {
                    self.loading = true;
                    self.videos.clear();
                    let channel_pairs: Vec<(String, String)> = channels
                        .iter()
                        .map(|c| (c.name.clone(), c.url.clone()))
                        .collect();
                    self.fetch_recent(channel_pairs);
                }
            }
            Tab::Saved => {
                self.context = Some(BrowseContext::Feed { tab });
                self.saved_channel_idx = 0;
                self.saved_focus_right = false;
                self.videos = self.cache.load_saved_videos();
                self.selected_index = 0;
            }
            _ => {
                self.context = Some(BrowseContext::Feed { tab });
                self.trigger_fetch();
            }
        }
    }

    fn next_tab(&mut self) {
        let tabs = Tab::visible_tabs(self.browser.is_some());
        let idx = tabs.iter().position(|t| *t == self.active_tab).unwrap_or(0);
        let next = tabs[(idx + 1) % tabs.len()];
        self.switch_tab(next);
    }

    fn prev_tab(&mut self) {
        let tabs = Tab::visible_tabs(self.browser.is_some());
        let idx = tabs.iter().position(|t| *t == self.active_tab).unwrap_or(0);
        let prev = tabs[(idx + tabs.len() - 1) % tabs.len()];
        self.switch_tab(prev);
    }

    pub fn trigger_initial_search(&mut self) {
        self.active_tab = Tab::Search;
        self.current_page = 1;
        self.context = Some(BrowseContext::Search {
            query: self.search_input.clone(),
        });
        self.trigger_fetch();
    }

    fn trigger_fetch(&mut self) {
        self.loading = true;
        self.error_message = None;
        self.videos.clear();
        self.selected_index = 0;
        self.thumbnails.clear_all();

        let context = match &self.context {
            Some(ctx) => ctx.clone(),
            None => return,
        };
        let count = self.results_per_page;
        let page = self.current_page;
        let tx = self.start_load();
        let browser = self.browser.clone();

        tokio::spawn(async move {
            let result = match context {
                BrowseContext::Search { ref query } => {
                    let total = count * page;
                    match ytdlp::search_videos(query, total, &browser).await {
                        Ok(videos) => {
                            let start = count * (page - 1);
                            let page_videos = videos.into_iter().skip(start).collect();
                            DataResult::SearchResults(page_videos)
                        }
                        Err(e) => DataResult::Error(e.to_string()),
                    }
                }
                BrowseContext::Feed { tab: Tab::Trending } => {
                    match ytdlp::fetch_trending(count, page, &browser).await {
                        Ok(videos) => DataResult::SearchResults(videos),
                        Err(e) => DataResult::Error(e.to_string()),
                    }
                }
                BrowseContext::Feed { tab } => {
                    let url = tab.feed_url().unwrap_or("");
                    match ytdlp::fetch_feed(url, count, page, &browser).await {
                        Ok(videos) => DataResult::SearchResults(videos),
                        Err(e) => DataResult::Error(e.to_string()),
                    }
                }
                BrowseContext::Channel {
                    ref url,
                    channel_tab,
                    ..
                } => {
                    // Playlist URLs go directly to fetch_feed, channel URLs use fetch_channel_videos
                    if url.contains("playlist?list=") {
                        match ytdlp::fetch_feed(url, count, page, &browser).await {
                            Ok(videos) => DataResult::SearchResults(videos),
                            Err(e) => DataResult::Error(e.to_string()),
                        }
                    } else {
                        let path = channel_tab.url_path();
                        match ytdlp::fetch_channel_videos(url, path, count, page, &browser).await {
                            Ok(result) => {
                                DataResult::ChannelResults(result.videos, result.channel_info)
                            }
                            Err(e) => DataResult::Error(e.to_string()),
                        }
                    }
                }
            };
            tx.send(result).await;
        });
    }

    fn browse_channel(&mut self) {
        if self.videos.is_empty() || self.loading {
            return;
        }

        let video = &self.videos[self.selected_index];
        let channel_url = match &video.channel_url {
            Some(url) => url.clone(),
            None => {
                self.error_message = Some("No channel URL available".to_string());
                return;
            }
        };
        let channel_name = video.display_channel().to_string();

        if let Some(ctx) = self.context.clone() {
            self.context_stack.push((
                ctx,
                self.videos.clone(),
                self.selected_index,
                self.current_page,
            ));
        }

        self.current_page = 1;
        self.context = Some(BrowseContext::Channel {
            name: channel_name,
            url: channel_url,
            channel_tab: ChannelTab::Videos,
        });
        self.trigger_fetch();
    }

    fn browse_channel_from_entry(&mut self) {
        if self.videos.is_empty() {
            return;
        }
        let video = &self.videos[self.selected_index];
        let channel_url = match video.browse_channel_url() {
            Some(url) => url,
            None => return,
        };
        let channel_name = video.display_title().to_string();

        if let Some(ctx) = self.context.clone() {
            self.context_stack.push((
                ctx,
                self.videos.clone(),
                self.selected_index,
                self.current_page,
            ));
        }

        self.current_page = 1;
        self.context = Some(BrowseContext::Channel {
            name: channel_name,
            url: channel_url,
            channel_tab: ChannelTab::Videos,
        });
        self.trigger_fetch();
    }

    fn browse_playlist(&mut self) {
        if self.videos.is_empty() {
            return;
        }
        let video = &self.videos[self.selected_index];
        let playlist_url = match video.playlist_url() {
            Some(url) => url,
            None => return,
        };
        let playlist_name = video.display_title().to_string();

        if let Some(ctx) = self.context.clone() {
            self.context_stack.push((
                ctx,
                self.videos.clone(),
                self.selected_index,
                self.current_page,
            ));
        }

        self.current_page = 1;
        // Treat playlist as a feed
        self.context = Some(BrowseContext::Channel {
            name: playlist_name,
            url: playlist_url,
            channel_tab: ChannelTab::Videos,
        });
        self.trigger_fetch();
    }

    fn cycle_channel_tab(&mut self) {
        if let Some(BrowseContext::Channel { channel_tab, .. }) = &mut self.context {
            *channel_tab = channel_tab.next();
            self.current_page = 1;
            self.trigger_fetch();
        }
    }

    fn cycle_channel_tab_prev(&mut self) {
        if let Some(BrowseContext::Channel { channel_tab, .. }) = &mut self.context {
            *channel_tab = channel_tab.prev();
            self.current_page = 1;
            self.trigger_fetch();
        }
    }

    fn set_channel_tab(&mut self, tab: ChannelTab) {
        if let Some(BrowseContext::Channel { channel_tab, .. }) = &mut self.context {
            if *channel_tab == tab {
                return;
            }
            *channel_tab = tab;
            self.current_page = 1;
            self.trigger_fetch();
        }
    }

    fn pop_context(&mut self) {
        if let Some((ctx, videos, selected, page)) = self.context_stack.pop() {
            self.context = Some(ctx);
            self.videos = videos;
            self.selected_index = selected;
            self.current_page = page;
            self.cancel_load();
            self.thumbnails.clear_all();
        }
    }

    fn toggle_save(&mut self) {
        if self.videos.is_empty() {
            return;
        }
        let video = self.videos[self.selected_index].clone();
        self.toggle_saved(&video);
    }

    /// Save or unsave a video or a playlist.
    fn toggle_saved(&mut self, video: &VideoEntry) {
        let video_id = video.id.as_deref().unwrap_or("");
        if video_id.is_empty() {
            return;
        }
        let kind = if video.is_playlist() {
            "playlist"
        } else {
            "video"
        };
        if self.cache.is_saved(video_id) {
            self.cache.unsave_video(video_id);
            self.notice = Some(format!("Removed {kind} from saved"));
        } else {
            self.cache.save_video(video);
            self.notice = Some(format!("Saved {kind}"));
        }
        // Load the Saved tab afresh next time.
        self.saved_tab_state.remove(&(Tab::Saved as u8));
    }

    fn page_saved_channel(&mut self, delta: i32) {
        if let Some(ch) = self.selected_saved_channel() {
            let new_page = (self.current_page as i32 + delta).max(1) as usize;
            if new_page == self.current_page {
                return;
            }
            self.current_page = new_page;
            self.loading = true;
            self.videos.clear();
            self.selected_index = 0;
            self.thumbnails.clear_all();
            let url = ch.url.clone();
            let count = self.results_per_page;
            let page = self.current_page;
            let tx = self.start_load();
            let browser = self.browser.clone();
            tokio::spawn(async move {
                match ytdlp::fetch_channel_videos(&url, "/videos", count, page, &browser).await {
                    Ok(result) => {
                        tx.send(DataResult::SearchResults(result.videos)).await;
                    }
                    Err(e) => {
                        tx.send(DataResult::Error(e.to_string())).await;
                    }
                }
            });
        }
    }

    fn load_saved_selection(&mut self) {
        self.cancel_load();
        self.thumbnails.clear_all();
        self.selected_index = 0;

        match self.saved_channel_idx {
            0 => self.videos = self.cache.load_saved_videos(),
            1 => self.videos = self.cache.load_saved_playlists(),
            _ => {
                // A channel selected — fetch recent videos
                if let Some(ch) = self.selected_saved_channel() {
                    self.loading = true;
                    self.videos.clear();
                    self.fetch_recent(vec![(ch.name, ch.url)]);
                }
            }
        }
    }

    /// The followed channel selected in the Saved tab's sidebar, if one is.
    fn selected_saved_channel(&self) -> Option<crate::data::cache::SavedChannel> {
        let idx = self.saved_channel_idx.checked_sub(SAVED_LISTS)?;
        self.cache.load_saved_channels().into_iter().nth(idx)
    }

    /// The playlist being browsed, if one is.
    fn open_playlist(&self) -> Option<VideoEntry> {
        let Some(BrowseContext::Channel { name, url, .. }) = &self.context else {
            return None;
        };
        let id = url.split_once("playlist?list=")?.1.split('&').next()?;
        // The row it was opened from knows more, such as its thumbnail.
        let row = self
            .context_stack
            .last()
            .and_then(|(_, videos, selected, _)| videos.get(*selected))
            .filter(|v| v.id.as_deref() == Some(id));
        Some(row.cloned().unwrap_or_else(|| VideoEntry {
            id: Some(id.to_string()),
            title: Some(name.clone()),
            channel: None,
            channel_url: None,
            duration: None,
            view_count: None,
            url: Some(url.clone()),
            webpage_url: None,
            thumbnails: None,
            live_status: None,
            upload_date: None,
            timestamp: None,
        }))
    }

    /// The channel that `S` follows: the one being browsed, or else the one
    /// that made the selected video.
    fn current_channel(&self) -> Option<(&str, &str)> {
        if self.screen == Screen::Detail {
            let detail = self.detail.as_ref()?;
            return Some((detail.channel.as_deref()?, detail.channel_url.as_deref()?));
        }
        if let Some(BrowseContext::Channel { name, url, .. }) = &self.context
            // Playlists are browsed as channels too, but are saved instead.
            && !url.contains("playlist?list=")
        {
            return Some((name, url));
        }
        let video = self.videos.get(self.selected_index)?;
        Some((video.channel.as_deref()?, video.channel_url.as_deref()?))
    }

    /// What `s` does to the selected video or playlist, for the key hints.
    pub fn save_hint(&self) -> &'static str {
        let id = self
            .videos
            .get(self.selected_index)
            .and_then(|v| v.id.as_deref());
        if id.is_some_and(|id| self.cache.is_saved(id)) {
            "unsave"
        } else {
            "save"
        }
    }

    /// What `S` does now, for the key hints; None when it does nothing.
    pub fn follow_hint(&self) -> Option<&'static str> {
        if self.screen == Screen::Browse
            && let Some(playlist) = self.open_playlist()
        {
            let saved = playlist.id.is_some_and(|id| self.cache.is_saved(&id));
            return Some(if saved {
                "unsave playlist"
            } else {
                "save playlist"
            });
        }
        let (_, url) = self.current_channel()?;
        Some(if self.cache.is_channel_saved(url) {
            "unfollow"
        } else {
            "follow"
        })
    }

    /// Start a load: its results replace those of any load still running.
    fn start_load(&mut self) -> LoadSender {
        self.load_id += 1;
        LoadSender {
            id: self.load_id,
            tx: self.data_tx.clone(),
        }
    }

    /// What's shown changed: ignore any load still running.
    fn cancel_load(&mut self) {
        self.load_id += 1;
        self.loading = false;
    }

    /// Load the recent videos of these channels, given as (name, URL).
    fn fetch_recent(&mut self, channels: Vec<(String, String)>) {
        let tx = self.start_load();
        let browser = self.browser.clone();
        tokio::spawn(async move {
            let feed = crate::data::rss::fetch_recent_feed(channels, &browser).await;
            tx.send(DataResult::SearchResults(feed.videos)).await;
            if !feed.failed.is_empty() {
                let message = format!("Couldn't load {}", feed.failed.join(", "));
                tx.send(DataResult::Error(message)).await;
            }
        });
    }

    /// Load the Feed tab afresh next time: the followed channels changed.
    fn forget_loaded_feed(&mut self) {
        self.saved_tab_state.remove(&(Tab::Feed as u8));
    }

    /// `S`: save the playlist being browsed, or else follow the channel.
    fn toggle_save_channel(&mut self) {
        use crate::data::cache::SavedChannel;
        if self.screen == Screen::Browse
            && let Some(playlist) = self.open_playlist()
        {
            self.toggle_saved(&playlist);
            return;
        }
        let Some((name, url)) = self
            .current_channel()
            .map(|(name, url)| (name.to_string(), url.to_string()))
        else {
            self.error_message = Some("No channel to follow here".to_string());
            return;
        };
        self.forget_loaded_feed();
        if self.cache.is_channel_saved(&url) {
            self.cache.unsave_channel(&url);
            self.notice = Some(format!("Unfollowed {name}"));
        } else {
            self.cache.save_channel(&SavedChannel {
                name: name.clone(),
                url: url.clone(),
            });
            self.notice = Some(format!("Following {name}"));
        }
    }

    fn copy_url(&mut self) {
        let url = self
            .videos
            .get(self.selected_index)
            .and_then(|v| v.youtube_url());
        self.copy_link(url);
    }

    /// Copies a video's link, and says whether that worked.
    fn copy_link(&mut self, url: Option<String>) {
        match url {
            Some(url) if crate::clipboard::copy(&url) => {
                self.notice = Some("Link copied".to_string());
            }
            Some(_) => self.error_message = Some("Couldn't copy the link".to_string()),
            None => self.error_message = Some("No link to copy".to_string()),
        }
    }

    fn next_page(&mut self) {
        // The feed is one long list, already loaded.
        let in_feed = matches!(self.context, Some(BrowseContext::Feed { tab: Tab::Feed }));
        if self.context.is_none() || self.loading || in_feed {
            return;
        }
        self.current_page += 1;
        self.trigger_fetch();
    }

    fn prev_page(&mut self) {
        if self.context.is_none() || self.loading || self.current_page <= 1 {
            return;
        }
        self.current_page -= 1;
        self.trigger_fetch();
    }

    fn open_detail(&mut self) {
        if self.videos.is_empty() {
            return;
        }
        let video = &self.videos[self.selected_index];
        let url = match video.youtube_url() {
            Some(url) => url,
            None => return,
        };

        self.screen = Screen::Detail;
        self.detail = None;
        self.detail_scroll = 0;

        // Trigger thumbnail load for the video in detail view
        if let Some(id) = &video.id {
            if !self.thumbnails.states.contains_key(id.as_str()) {
                // It should already be loaded from browse, but just in case
            }
        }

        let tx = self.start_load();
        let browser = self.browser.clone();

        tokio::spawn(async move {
            let result = match ytdlp::fetch_video_detail(&url, &browser).await {
                Ok(detail) => DataResult::VideoDetail(detail),
                Err(e) => DataResult::Error(e.to_string()),
            };
            tx.send(result).await;
        });
    }

    fn copy_url_detail(&mut self) {
        let url = self.detail.as_ref().and_then(|d| d.youtube_url());
        self.copy_link(url);
    }

    async fn play_from_detail(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let url = match self.detail.as_ref().and_then(|d| d.youtube_url()) {
            Some(url) => url,
            None => {
                self.error_message = Some("No URL available".to_string());
                return Ok(());
            }
        };
        let title = self
            .detail
            .as_ref()
            .and_then(|d| d.title.clone())
            .unwrap_or_default();

        if self.player_mode.is_gui() {
            // One at a time: end what the mini player plays.
            if self.now_playing.is_some() {
                self.stop_playback();
            }
            match player::play_detached(&url, self.player_mode, &self.config).await {
                Ok(()) => {
                    self.error_message = Some(format!("Opened in {}", self.player_mode.label()));
                }
                Err(e) => {
                    self.error_message = Some(format!("Playback error: {e}"));
                }
            }
        } else {
            let channel = self.detail.as_ref().and_then(|d| d.channel.clone());
            let queue = vec![QueueItem {
                url,
                title,
                channel,
            }];
            self.start_playback(queue, 0, terminal)?;
        }

        Ok(())
    }

    fn handle_data_result(&mut self, result: DataResult) {
        self.loading = false;
        match result {
            DataResult::SearchResults(videos) => {
                self.videos = videos;
                self.selected_index = 0;
            }
            DataResult::ChannelResults(videos, info) => {
                self.videos = videos;
                self.selected_index = 0;
                if info.is_some() {
                    self.channel_info = info;
                }
            }
            DataResult::VideoDetail(detail) => {
                self.detail = Some(detail);
            }
            DataResult::Error(msg) => {
                self.error_message = Some(msg);
                if self.screen == Screen::Detail && self.detail.is_none() {
                    self.screen = Screen::Browse;
                }
            }
        }
    }

    fn handle_thumbnail_event(&mut self, event: ThumbnailEvent) {
        match event {
            ThumbnailEvent::Downloaded { video_id, path } => {
                self.thumbnails.mark_downloaded(&video_id, path);
                self.thumbnails.start_encoding(&video_id);
            }
            ThumbnailEvent::Failed { video_id } => {
                self.thumbnails.mark_failed(&video_id);
            }
        }
    }

    fn trigger_thumbnail_loads(&mut self) {
        if !self.thumbnails.has_picker() {
            return;
        }

        for video in &self.videos {
            let video_id = match &video.id {
                Some(id) if !id.is_empty() => id.clone(),
                _ => continue,
            };

            if self.thumbnails.states.contains_key(&video_id) {
                continue;
            }

            let urls = video.thumbnail_urls();
            if urls.is_empty() {
                continue;
            }

            self.thumbnails.mark_fetching(&video_id);

            let thumb_tx = self.thumb_tx.clone();
            let cache_thumb_dir = self.cache.thumbnail_dir.clone();

            tokio::spawn(async move {
                // ".hd": the larger thumbnails, kept apart from older small copies.
                let path = cache_thumb_dir.join(format!("{video_id}.hd.jpg"));
                // Check cache — reject files under 2KB (likely generic placeholder icons)
                let cached_ok = path.exists()
                    && tokio::fs::metadata(&path)
                        .await
                        .map(|m| m.len() > 2048)
                        .unwrap_or(false);
                let mut downloaded = cached_ok;
                if !cached_ok {
                    for url in urls {
                        let Ok(resp) = reqwest::get(&url).await else {
                            continue;
                        };
                        if !resp.status().is_success() {
                            continue;
                        }
                        let Ok(bytes) = resp.bytes().await else {
                            continue;
                        };
                        if bytes.len() > 2048 && tokio::fs::write(&path, &bytes).await.is_ok() {
                            downloaded = true;
                            break;
                        }
                    }
                }
                let result = if downloaded {
                    ThumbnailEvent::Downloaded {
                        video_id: video_id.clone(),
                        path,
                    }
                } else {
                    ThumbnailEvent::Failed {
                        video_id: video_id.clone(),
                    }
                };
                let _ = thumb_tx.send(result).await;
            });
        }
    }

    async fn play_all(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        if self.videos.is_empty() {
            return Ok(());
        }

        // Get the playlist/channel URL if we have one, or build a list from current videos
        let context_url = match &self.context {
            Some(BrowseContext::Channel { url, .. }) => Some(url.clone()),
            _ => None,
        };

        if self.player_mode.is_gui() {
            // One at a time: end what the mini player plays.
            if self.now_playing.is_some() {
                self.stop_playback();
            }
            if self.player_mode == PlayerMode::Mpv {
                // mpv handles playlist/channel URLs natively
                let url = context_url.unwrap_or_else(|| {
                    self.videos[self.selected_index]
                        .youtube_url()
                        .unwrap_or_default()
                });
                match player::play_detached(&url, self.player_mode, &self.config).await {
                    Ok(()) => {
                        self.error_message =
                            Some(format!("Playing all in {}", self.player_mode.label()));
                    }
                    Err(e) => {
                        self.error_message = Some(format!("Playback error: {e}"));
                    }
                }
            } else {
                // VLC: resolve each video URL and pass as playlist
                let urls: Vec<String> = self.videos[self.selected_index..]
                    .iter()
                    .filter(|v| v.is_video())
                    .filter_map(|v| v.youtube_url())
                    .collect();
                match player::play_detached_playlist(&urls, self.player_mode, &self.config).await {
                    Ok(()) => {
                        self.error_message = Some(format!(
                            "Playing {} tracks in {}",
                            urls.len(),
                            self.player_mode.label()
                        ));
                    }
                    Err(e) => {
                        self.error_message = Some(format!("Playback error: {e}"));
                    }
                }
            }
        } else {
            // Play the list in the TUI, starting from the selected video.
            let (queue, index) = self.queue_from(self.selected_index, None);
            self.start_playback(queue, index, terminal)?;
        }

        Ok(())
    }

    /// Mouse: clicks on what the last frame drew there, and the wheel.
    async fn handle_mouse(
        &mut self,
        mouse: crossterm::event::MouseEvent,
        terminal: &mut DefaultTerminal,
    ) -> Result<()> {
        use crossterm::event::{MouseButton, MouseEventKind};
        let (col, row) = (mouse.column, mouse.row);
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|h| h.area.contains(ratatui::layout::Position::new(col, row)))
            .map(|h| h.hit);
        let click = mouse.kind == MouseEventKind::Down(MouseButton::Left);

        // A click anywhere closes a popup.
        if click {
            if self.show_quit_confirm {
                self.show_quit_confirm = false;
                return Ok(());
            }
            if self.show_queue {
                self.show_queue = false;
                return Ok(());
            }
            if self.show_help {
                self.show_help = false;
                return Ok(());
            }
            if self.player_help {
                self.player_help = false;
                return Ok(());
            }
        }

        if self.show_queue {
            match mouse.kind {
                MouseEventKind::ScrollDown => self.move_queue_selection(1),
                MouseEventKind::ScrollUp => self.move_queue_selection(-1),
                _ => {}
            }
            return Ok(());
        }

        // The mini player: a click on the video brings it back to full size.
        if self.screen != Screen::Player
            && (self.drag_seek.is_some() || matches!(hit, Some(Hit::Progress | Hit::Video)))
        {
            if click && hit == Some(Hit::Video) {
                self.maximize_player();
            } else {
                self.handle_player_mouse(mouse.kind, hit, col);
            }
            return Ok(());
        }

        match self.screen {
            Screen::Player => self.handle_player_mouse(mouse.kind, hit, col),
            Screen::Detail => match mouse.kind {
                MouseEventKind::ScrollDown => {
                    self.handle_detail_input(KeyCode::Down, KeyModifiers::NONE, terminal)
                        .await?
                }
                MouseEventKind::ScrollUp => {
                    self.handle_detail_input(KeyCode::Up, KeyModifiers::NONE, terminal)
                        .await?
                }
                _ => {}
            },
            Screen::Browse if !self.search_active => match (mouse.kind, hit) {
                (MouseEventKind::ScrollDown, _) => {
                    self.handle_normal_input(KeyCode::Down, KeyModifiers::NONE, terminal)
                        .await?
                }
                (MouseEventKind::ScrollUp, _) => {
                    self.handle_normal_input(KeyCode::Up, KeyModifiers::NONE, terminal)
                        .await?
                }
                (_, Some(Hit::Tab(n))) if click => {
                    let digit = char::from_digit(n as u32, 10).unwrap_or('1');
                    self.handle_normal_input(KeyCode::Char(digit), KeyModifiers::NONE, terminal)
                        .await?
                }
                (_, Some(Hit::ChannelTab(i))) if click => {
                    let tab = [
                        ChannelTab::Videos,
                        ChannelTab::Playlists,
                        ChannelTab::Shorts,
                    ];
                    if let Some(tab) = tab.get(i) {
                        self.set_channel_tab(*tab);
                    }
                }
                (_, Some(Hit::Row(i))) if click => {
                    // Click selects; a second click on it plays (or opens).
                    let double = self.is_double_click(Hit::Row(i));
                    self.saved_focus_right = true;
                    self.selected_index = i;
                    if double {
                        self.handle_normal_input(KeyCode::Enter, KeyModifiers::NONE, terminal)
                            .await?;
                    }
                }
                (_, Some(Hit::SavedEntry(i))) if click => {
                    self.saved_focus_right = false;
                    self.saved_channel_idx = i;
                    self.load_saved_selection();
                }
                _ => {}
            },
            Screen::Browse => {}
        }
        Ok(())
    }

    /// Whether a click on `hit` follows another one on it closely enough to
    /// count as a double click.
    fn is_double_click(&mut self, hit: Hit) -> bool {
        let now = std::time::Instant::now();
        let double = matches!(self.last_click, Some((at, last)) if last == hit
            && now.duration_since(at) < Duration::from_millis(400));
        self.last_click = if double { None } else { Some((now, hit)) };
        double
    }

    /// Mouse in the player: the progress bar seeks (on release, so
    /// dragging doesn't seek a stream on every step), the video pauses (a
    /// double click goes fullscreen), the wheel sets the volume.
    fn handle_player_mouse(
        &mut self,
        kind: crossterm::event::MouseEventKind,
        hit: Option<Hit>,
        col: u16,
    ) {
        use crossterm::event::{MouseButton, MouseEventKind};
        let bar = self
            .hits
            .iter()
            .find(|h| h.hit == Hit::Progress)
            .map(|h| h.area);
        let fraction_at = |col: u16| {
            bar.map(|b| {
                (f64::from(col.saturating_sub(b.x)) / f64::from(b.width.max(1))).clamp(0.0, 1.0)
            })
        };
        let double = if kind == MouseEventKind::Down(MouseButton::Left) && hit == Some(Hit::Video) {
            self.is_double_click(Hit::Video)
        } else {
            false
        };
        let Some(np) = self.now_playing.as_mut() else {
            return;
        };
        match (kind, hit) {
            (MouseEventKind::ScrollUp, _) => np.change_volume(5.0),
            (MouseEventKind::ScrollDown, _) => np.change_volume(-5.0),
            (MouseEventKind::Down(MouseButton::Left), Some(Hit::Progress)) => {
                self.drag_seek = fraction_at(col);
            }
            (MouseEventKind::Drag(MouseButton::Left), _) if self.drag_seek.is_some() => {
                self.drag_seek = fraction_at(col);
            }
            (MouseEventKind::Up(MouseButton::Left), _) => {
                if let Some(fraction) = self.drag_seek.take() {
                    np.seek_to_fraction(fraction);
                }
            }
            (MouseEventKind::Down(MouseButton::Left), Some(Hit::Video)) => {
                if double {
                    // The first click paused; undo that, and go fullscreen.
                    np.toggle_pause();
                    np.fullscreen = !np.fullscreen;
                } else {
                    np.toggle_pause();
                }
            }
            _ => {}
        }
    }

    /// The playable videos of the current list from `start` on, and the
    /// position in that queue of the video at `selected` (or the first).
    fn queue_from(&self, start: usize, selected: Option<usize>) -> (Vec<QueueItem>, usize) {
        let mut queue = Vec::new();
        let mut index = 0;
        for (i, video) in self.videos.iter().enumerate().skip(start) {
            let Some(url) = video.is_video().then(|| video.youtube_url()).flatten() else {
                continue;
            };
            if Some(i) == selected {
                index = queue.len();
            }
            queue.push(QueueItem {
                url,
                title: video.display_title().to_string(),
                channel: video.channel.clone(),
            });
        }
        (queue, index)
    }

    /// Plays `playlist` from `index` in the TUI. What's queued plays after that
    /// video, before the rest.
    fn start_playback(
        &mut self,
        playlist: Vec<QueueItem>,
        index: usize,
        terminal: &mut DefaultTerminal,
    ) -> Result<()> {
        match self.lineup.start(playlist, index) {
            Some(item) => self.play_full_size(item, terminal),
            None => Ok(()),
        }
    }

    fn play_full_size(&mut self, item: QueueItem, terminal: &mut DefaultTerminal) -> Result<()> {
        let size = terminal.size()?;
        let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
        self.thumbnails.clear_all();
        self.return_screen = self.screen;
        self.screen = Screen::Player;
        self.player_help = false;
        // One that plays on in the mini player makes way; its volume stays.
        let last = self.now_playing.take();
        if let Some(last) = &last {
            last.stop();
        }
        let mut np = NowPlaying::start(
            item,
            self.browser.clone(),
            ui::player::video_rect(area, false),
            crate::playback::DisplaySettings::load(),
            self.thumbnails.supports_pixels(),
        );
        if let Some(last) = last {
            np.set_volume(last.volume, last.muted);
            np.mini_picture = last.mini_picture;
        }
        self.now_playing = Some(np);
        self.repaint = true;
        Ok(())
    }

    /// Stops the video and goes back to where playback started.
    fn stop_playback(&mut self) {
        if let Some(np) = self.now_playing.take() {
            np.stop();
        }
        // The queue stays, for the next video.
        self.lineup.clear_playlist();
        self.player_help = false;
        self.drag_seek = None;
        if self.screen == Screen::Player {
            self.screen = self.return_screen;
        }
        self.thumbnails.clear_all();
        self.repaint = true;
    }

    /// The next video: from the queue, or else the playlist.
    fn play_next(&mut self) {
        if let Some(np) = self.now_playing.as_mut()
            && let Some(item) = self.lineup.advance()
        {
            np.play(item);
            // The queue popup keeps its video selected.
            self.queue_selected = self.queue_selected.saturating_sub(1);
        }
    }

    /// Back to the start of this video, or (near its start) the one before.
    fn play_previous(&mut self) {
        let Some(np) = self.now_playing.as_mut() else {
            return;
        };
        if np.is_under_way() {
            np.seek_to_fraction(0.0);
            return;
        }
        match self.lineup.back() {
            Some(item) => np.play(item),
            None => np.seek_to_fraction(0.0),
        }
    }

    /// The selected entry of the list, if it's a video.
    fn selected_item(&self) -> Option<QueueItem> {
        let video = self.videos.get(self.selected_index)?;
        Some(QueueItem {
            url: video.is_video().then(|| video.youtube_url()).flatten()?,
            title: video.display_title().to_string(),
            channel: video.channel.clone(),
        })
    }

    /// The video whose details show.
    fn detail_item(&self) -> Option<QueueItem> {
        let detail = self.detail.as_ref()?;
        Some(QueueItem {
            url: detail.youtube_url()?,
            title: detail.title.clone().unwrap_or_default(),
            channel: detail.channel.clone(),
        })
    }

    /// Queues the selected video: to play next (`first`), or last.
    fn enqueue_selected(&mut self, first: bool) {
        match self.selected_item() {
            Some(item) => self.enqueue(item, first),
            None if self.videos.is_empty() => {}
            None => {
                self.error_message = Some("Only videos can be queued; open this first".to_string());
            }
        }
    }

    /// Queues the video whose details show.
    fn enqueue_detail(&mut self, first: bool) {
        if let Some(item) = self.detail_item() {
            self.enqueue(item, first);
        }
    }

    /// Downloads a video, or its sound, into the current directory, in the
    /// background.
    fn download(&mut self, item: QueueItem, kind: Kind) {
        if self
            .downloads
            .iter()
            .any(|d| d.url == item.url && d.kind == kind)
        {
            self.announce("Already downloading this".to_string());
            return;
        }
        let directory = std::env::current_dir()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "the current directory".to_string());
        let what = match kind {
            Kind::Video => "Downloading",
            Kind::Audio => "Downloading the sound (mp3)",
        };
        self.announce(format!("{what} to {directory}"));
        download::start(
            item.url.clone(),
            kind,
            self.browser.clone(),
            self.download_tx.clone(),
        );
        self.downloads.push(Download {
            url: item.url,
            kind,
            title: item.title,
            progress: Progress::Starting,
        });
    }

    fn handle_download_event(&mut self, event: DownloadEvent) {
        match event {
            DownloadEvent::Progress { url, kind, percent } => {
                let found = self
                    .downloads
                    .iter_mut()
                    .find(|d| d.url == url && d.kind == kind);
                if let Some(download) = found {
                    download.progress.update(percent);
                }
            }
            DownloadEvent::Done { url, kind, result } => {
                let found = self
                    .downloads
                    .iter()
                    .position(|d| d.url == url && d.kind == kind);
                let Some(at) = found else {
                    return;
                };
                let title = self.downloads.remove(at).title;
                match result {
                    Ok(file) => self.announce(format!("Downloaded {file}")),
                    Err(error) => {
                        let message = format!("Couldn't download {title}: {error}");
                        if self.screen == Screen::Player {
                            self.announce(message);
                        } else {
                            self.error_message = Some(message);
                        }
                    }
                }
            }
        }
    }

    /// Shows a notice in the status bar, and at full size by the controls.
    fn announce(&mut self, message: String) {
        if self.screen == Screen::Player
            && let Some(np) = self.now_playing.as_mut()
        {
            np.say(message);
        } else {
            self.notice = Some(message);
        }
    }

    fn enqueue(&mut self, item: QueueItem, first: bool) {
        let title = item.title.clone();
        if first {
            self.lineup.push_front(item);
        } else {
            self.lineup.push_back(item);
        }
        let place = if first {
            "Plays next".to_string()
        } else {
            format!("Queued, number {}", self.lineup.queue().len())
        };
        // Without a video to follow, the queue has to be started.
        let how = if self.now_playing.is_none() {
            " (Q to open the queue)"
        } else {
            ""
        };
        self.notice = Some(format!("{place}{how}: {title}"));
    }

    fn open_queue(&mut self) {
        self.show_queue = true;
        self.queue_selected = 0;
    }

    fn move_queue_selection(&mut self, by: isize) {
        let last = self.lineup.upcoming().saturating_sub(1);
        self.queue_selected = self.queue_selected.saturating_add_signed(by).min(last);
    }

    fn handle_queue_input(&mut self, key: KeyCode, terminal: &mut DefaultTerminal) -> Result<()> {
        match key {
            KeyCode::Char('j') | KeyCode::Down => self.move_queue_selection(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_queue_selection(-1),
            KeyCode::Enter => {
                if let Some(item) = self.lineup.take(self.queue_selected) {
                    self.show_queue = false;
                    match self.now_playing.as_mut() {
                        Some(np) => np.play(item),
                        None => self.play_full_size(item, terminal)?,
                    }
                }
            }
            KeyCode::Char('x' | 'd') | KeyCode::Delete => {
                self.lineup.remove(self.queue_selected);
            }
            KeyCode::Char('c') => self.lineup.clear_queue(),
            KeyCode::Char('C') => self.lineup.clear_playlist(),
            KeyCode::Char(' ') => {
                if let Some(np) = self.now_playing.as_ref() {
                    np.toggle_pause();
                }
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => self.show_queue = false,
            _ => {}
        }
        // Removing can leave the selection past the end.
        self.move_queue_selection(0);
        Ok(())
    }

    /// Back to browsing, with the video playing on in the mini player.
    fn minimize_player(&mut self) {
        self.player_help = false;
        self.drag_seek = None;
        self.screen = self.return_screen;
        self.thumbnails.clear_all();
    }

    /// From the mini player to the whole screen.
    fn maximize_player(&mut self) {
        self.drag_seek = None;
        self.return_screen = self.screen;
        self.screen = Screen::Player;
        self.thumbnails.clear_all();
    }

    /// Where the mini player goes, when it shows.
    fn mini_areas(&self, area: ratatui::layout::Rect) -> Option<ui::mini::Areas> {
        let np = self.now_playing.as_ref()?;
        (self.screen != Screen::Player)
            .then(|| ui::mini::areas(area, np.mini_picture, self.thumbnails.font_size()))
    }

    /// The areas drawn over the video, which it must leave alone.
    fn video_overlays(&self, terminal: &DefaultTerminal) -> Result<Vec<tplay::Rect>> {
        let size = terminal.size()?;
        let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
        let mini = self.mini_areas(area);
        let mut overlays = Vec::new();
        if self.screen == Screen::Player && self.player_help {
            overlays.push(ui::player::help_area(area));
        }
        if self.show_help {
            overlays.push(ui::help::popup_area(area, mini.is_some()));
        }
        if self.show_queue {
            overlays.push(ui::queue::popup_area(area));
        }
        if self.show_quit_confirm {
            overlays.push(ui::confirm::popup_area(area));
        }
        if let Some(mini) = mini.filter(|m| m.picture.is_none()) {
            overlays.push(ui::mini::parking_rect(mini.player));
        }
        Ok(overlays.into_iter().map(ui::player::to_tplay).collect())
    }

    /// Keys for the mini player, on any screen. Returns whether it was one.
    fn handle_mini_input(&mut self, key: KeyCode) -> bool {
        let Some(np) = self.now_playing.as_mut() else {
            return false;
        };
        match key {
            KeyCode::Char('b') => self.maximize_player(),
            KeyCode::Char(' ') => np.toggle_pause(),
            KeyCode::Char('n') => self.play_next(),
            KeyCode::Char('N') => self.play_previous(),
            KeyCode::Char(',') => np.seek_by(-10.0),
            KeyCode::Char('.') => np.seek_by(10.0),
            KeyCode::Char('-') => np.change_volume(-10.0),
            KeyCode::Char('+' | '=') => np.change_volume(10.0),
            KeyCode::Char('m') => np.toggle_mute(),
            KeyCode::Char('v') if np.mini_picture => np.toggle_pixels(),
            // `v` brings a hidden picture back, too.
            KeyCode::Char('v' | 'V') => {
                np.mini_picture = !np.mini_picture;
                self.thumbnails.clear_all();
            }
            KeyCode::Char('X') => self.stop_playback(),
            _ => return false,
        }
        true
    }

    /// Once per loop. Keeps the playing video going: the next one when it ends,
    /// and its place on the screen.
    fn update_player(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let size = terminal.size()?;
        let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
        let full = self.screen == Screen::Player;
        let Some(np) = self.now_playing.as_mut() else {
            if full {
                self.screen = self.return_screen;
            }
            return Ok(());
        };
        np.tick();
        if np.status.state == tplay::State::Ended {
            if self.lineup.has_next() {
                self.play_next();
                // Clear the last one's picture.
                self.repaint |= full;
            } else if !full {
                self.stop_playback();
                return Ok(());
            }
        }

        let (rect, shown) = match self.mini_areas(area) {
            Some(mini) => (
                mini.picture
                    .unwrap_or_else(|| ui::mini::parking_rect(mini.player)),
                mini.picture.is_some(),
            ),
            None => {
                let fullscreen = self.now_playing.as_ref().is_some_and(|np| np.fullscreen);
                (ui::player::areas(area, fullscreen).video, true)
            }
        };
        let rect = ui::player::to_tplay(rect);
        let overlays = self.video_overlays(terminal)?;
        let Some(np) = self.now_playing.as_mut() else {
            return Ok(());
        };
        // Claim the cells of a new popup before it's drawn. (Those of one that
        // closed go back after drawing.)
        if overlays.iter().any(|o| !np.overlays().contains(o)) {
            np.set_overlays(overlays);
        }
        np.show_picture(shown);
        if rect != np.viewport() {
            np.set_viewport(rect);
            self.repaint = true;
        }
        Ok(())
    }

    fn handle_player_input(&mut self, key: KeyEvent) -> Result<()> {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.stop_playback();
            self.running = false;
            return Ok(());
        }
        if self.player_help {
            // Any key closes the help.
            self.player_help = false;
            return Ok(());
        }
        let Some(np) = self.now_playing.as_mut() else {
            return Ok(());
        };
        match key.code {
            KeyCode::Char(' ') | KeyCode::Char('k') => np.toggle_pause(),
            KeyCode::Left => np.seek_by(-5.0),
            KeyCode::Right => np.seek_by(5.0),
            KeyCode::Char('j') => np.seek_by(-10.0),
            KeyCode::Char('l') => np.seek_by(10.0),
            KeyCode::Up => np.change_volume(10.0),
            KeyCode::Down => np.change_volume(-10.0),
            KeyCode::Char('m') => np.toggle_mute(),
            KeyCode::Char('n') => self.play_next(),
            KeyCode::Char('p') => self.play_previous(),
            KeyCode::Char('Q') => self.open_queue(),
            KeyCode::Char('g') => np.toggle_gray(),
            KeyCode::Char('v') => np.toggle_pixels(),
            KeyCode::Char('f') => np.fullscreen = !np.fullscreen,
            KeyCode::Char('b') => self.minimize_player(),
            KeyCode::Char(key @ ('D' | 'A')) => {
                let item = np.current().clone();
                self.download(item, download_kind(key));
            }
            KeyCode::Char(digit @ '0'..='9') => np.set_mode(digit as u32 - '0' as u32),
            // Shift+1 to Shift+9: jump to 10% .. 90%.
            KeyCode::Char(c @ ('!' | '@' | '#' | '$' | '%' | '^' | '&' | '*' | '(')) => {
                let tenths = "!@#$%^&*(".find(c).map_or(0, |i| i + 1);
                np.seek_to_fraction(tenths as f64 / 10.0);
            }
            KeyCode::Char('?') => {
                self.player_help = true;
            }
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace => self.stop_playback(),
            _ => {}
        }
        Ok(())
    }

    async fn play_selected(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        if self.videos.is_empty() {
            return Ok(());
        }

        let video = &self.videos[self.selected_index];
        let url = match video.youtube_url() {
            Some(url) => url,
            None => {
                self.error_message = Some("No URL available for this video".to_string());
                return Ok(());
            }
        };

        if self.player_mode.is_gui() {
            // One at a time: end what the mini player plays.
            if self.now_playing.is_some() {
                self.stop_playback();
            }
            // GUI players: spawn detached, stay in TUI
            match player::play_detached(&url, self.player_mode, &self.config).await {
                Ok(()) => {
                    self.error_message = Some(format!("Opened in {}", self.player_mode.label()));
                }
                Err(e) => {
                    self.error_message = Some(format!("Playback error: {e}"));
                }
            }
        } else {
            // Play in the TUI, with the rest of the list queued after it.
            let (queue, index) = self.queue_from(0, Some(self.selected_index));
            self.start_playback(queue, index, terminal)?;
        }

        Ok(())
    }
}

/// Clears the screen and makes the next draw repaint everything.
///
/// `Terminal::clear` asks the terminal for the cursor position first and
/// waits for the reply on stdin, where the event reader can take it (the
/// app then fails with "cursor position could not be read"). Clearing
/// directly and blanking ratatui's previous frame avoids the round trip.
pub fn clear_screen(terminal: &mut DefaultTerminal) -> Result<()> {
    crossterm::execute!(
        std::io::stdout(),
        crossterm::terminal::Clear(crossterm::terminal::ClearType::All)
    )?;
    // After a draw, the current buffer is already blank; this blanks the
    // previous frame too, so the next draw sends every non-blank cell.
    terminal.swap_buffers();
    Ok(())
}

/// What `D` (the video) and `A` (just the sound) download.
fn download_kind(key: char) -> Kind {
    if key == 'A' { Kind::Audio } else { Kind::Video }
}
