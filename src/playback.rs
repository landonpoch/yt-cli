//! In-app playback: a queue of videos played in the terminal with the
//! tplay library, inside the TUI's own layout.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tplay::{Options, Player, Rect, State, Status};

/// One video in the play queue.
#[derive(Clone, Debug)]
pub struct QueueItem {
    pub url: String,
    pub title: String,
    pub channel: Option<String>,
}

/// Display modes, as tplay's keys 3, 4 and 5 select them.
pub const MODE_FULL_BLOCK: u32 = tplay::modes::FULL_BLOCK;
pub const MODE_HALF_BLOCK: u32 = tplay::modes::HALF_BLOCK;
pub const MODE_SEXTANT: u32 = tplay::modes::SEXTANT;
/// Real pixels (kitty graphics protocol; experimental).
pub const MODE_PIXELS: u32 = tplay::modes::PIXELS;

pub fn mode_label(mode: u32) -> &'static str {
    match mode {
        MODE_FULL_BLOCK => "blocks",
        MODE_HALF_BLOCK => "half blocks",
        MODE_SEXTANT => "sextants",
        MODE_PIXELS => "pixels",
        0 => "ascii",
        _ => "ascii",
    }
}

/// The video playing now, the queue around it, and the viewer's settings
/// (kept across videos).
pub struct NowPlaying {
    pub queue: Vec<QueueItem>,
    pub index: usize,
    player: Player,
    pub status: Status,
    pub fullscreen: bool,
    /// Percent; 100 is the video's own level.
    pub volume: f64,
    pub muted: bool,
    pub mode: u32,
    /// The text mode to go back to from pixels.
    text_mode: u32,
    pub gray: bool,
    /// A short message for the transport bar ("Volume 80%"), and when it goes.
    pub flash: Option<(String, Instant)>,
    browser: Option<String>,
    viewport: Rect,
}

impl NowPlaying {
    pub fn start(
        queue: Vec<QueueItem>,
        index: usize,
        browser: Option<String>,
        viewport: Rect,
    ) -> Self {
        let mode = MODE_SEXTANT;
        let player = Self::spawn(&queue[index], &browser, viewport, mode, false);
        let status = player.status();
        Self {
            queue,
            index,
            player,
            status,
            fullscreen: false,
            volume: 100.0,
            muted: false,
            mode,
            text_mode: mode,
            gray: false,
            flash: None,
            browser,
            viewport,
        }
    }

    fn spawn(
        item: &QueueItem,
        browser: &Option<String>,
        viewport: Rect,
        mode: u32,
        gray: bool,
    ) -> Player {
        let options = Options {
            browser: browser.clone(),
            start_mode: Some(mode),
            gray,
            ..Default::default()
        };
        Player::start(&item.url, &options, viewport)
    }

    pub fn current(&self) -> &QueueItem {
        &self.queue[self.index]
    }

    pub fn output_lock(&self) -> Arc<Mutex<()>> {
        self.player.output_lock_handle()
    }

    /// Refreshes the status; moves on to the next video when one ends.
    pub fn tick(&mut self) {
        self.status = self.player.status();
        if self.status.state == State::Ended && self.index + 1 < self.queue.len() {
            self.go_to(self.index + 1);
        }
        if self
            .flash
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() > *until)
        {
            self.flash = None;
        }
    }

    fn say(&mut self, message: impl Into<String>) {
        self.flash = Some((message.into(), Instant::now() + Duration::from_millis(1500)));
    }

    pub fn has_next(&self) -> bool {
        self.index + 1 < self.queue.len()
    }

    pub fn has_previous(&self) -> bool {
        self.index > 0
    }

    pub fn next(&mut self) {
        if self.has_next() {
            self.go_to(self.index + 1);
        }
    }

    /// Back to the start of this video, or (near its start) the one before.
    pub fn previous(&mut self) {
        if self.status.position > Duration::from_secs(3) || !self.has_previous() {
            self.player.seek_to(0.0);
            return;
        }
        self.go_to(self.index - 1);
    }

    /// Plays queue item `index`, keeping volume, mode and grayscale.
    fn go_to(&mut self, index: usize) {
        self.player.stop();
        self.index = index;
        self.player = Self::spawn(
            &self.queue[index],
            &self.browser,
            self.viewport,
            self.mode,
            self.gray,
        );
        if self.volume != 100.0 {
            self.player.set_volume(self.volume);
        }
        if self.muted {
            self.player.toggle_mute();
        }
        self.status = self.player.status();
    }

    /// Moves the video (layout change, resize, fullscreen).
    pub fn set_viewport(&mut self, viewport: Rect) {
        if viewport != self.viewport {
            self.viewport = viewport;
            self.player.set_viewport(viewport);
        }
    }

    pub fn viewport(&self) -> Rect {
        self.viewport
    }

    pub fn redraw(&self) {
        self.player.redraw();
    }

    pub fn set_overlays(&self, overlays: &[Rect]) {
        self.player.set_overlays(overlays);
    }

    pub fn toggle_pause(&self) {
        self.player.toggle_pause();
    }

    pub fn seek_by(&mut self, seconds: f64) {
        self.player.seek_by(seconds);
        let sign = if seconds < 0.0 { "−" } else { "+" };
        self.say(format!("{sign}{}s", seconds.abs()));
    }

    pub fn seek_to_fraction(&self, fraction: f64) {
        self.player.seek_to_fraction(fraction);
    }

    pub fn change_volume(&mut self, delta: f64) {
        self.volume = (self.volume + delta).clamp(0.0, 150.0);
        self.player.set_volume(self.volume);
        self.say(format!("Volume {:.0}%", self.volume));
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.player.toggle_mute();
        self.say(if self.muted { "Muted" } else { "Sound on" });
    }

    /// Real pixels on or off (back to the last text mode).
    pub fn toggle_pixels(&mut self) {
        let mode = if self.mode == MODE_PIXELS {
            self.text_mode
        } else {
            MODE_PIXELS
        };
        self.set_mode(mode);
    }

    pub fn set_mode(&mut self, mode: u32) {
        if mode != MODE_PIXELS {
            self.text_mode = mode;
        }
        self.mode = mode;
        self.player.set_mode(mode);
        self.say(format!("Display: {}", mode_label(mode)));
    }

    pub fn toggle_gray(&mut self) {
        self.gray = !self.gray;
        self.player.set_gray(self.gray);
        self.say(if self.gray { "Grayscale" } else { "Color" });
    }

    pub fn stop(&self) {
        self.player.stop();
    }
}
