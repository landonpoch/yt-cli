//! In-app playback: a queue of videos played in the terminal with the
//! tplay library, inside the TUI's own layout.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tplay::{Options, Player, Rect, State, Status};

/// How videos are drawn, remembered between videos and between runs
/// (in ~/.config/yt-cli/player.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// The display mode (a character set, or pixels).
    pub mode: u32,
    /// The character mode to go back to from pixels.
    pub text_mode: u32,
    pub gray: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            mode: MODE_SEXTANT,
            text_mode: MODE_SEXTANT,
            gray: false,
        }
    }
}

impl DisplaySettings {
    fn path() -> std::path::PathBuf {
        crate::config::Config::config_path().with_file_name("player.json")
    }

    /// The saved settings, or the defaults (sextants) when there are none.
    pub fn load() -> Self {
        let saved: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let text_mode = if saved.text_mode <= 9 {
            saved.text_mode
        } else {
            MODE_SEXTANT
        };
        let mode = if saved.mode <= 9 || saved.mode == MODE_PIXELS {
            saved.mode
        } else {
            text_mode
        };
        Self {
            mode,
            text_mode,
            gray: saved.gray,
        }
    }

    /// Saves the settings (best effort: playback goes on if it can't).
    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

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
    /// Whether the terminal can show pixels (kitty graphics protocol).
    pixels_supported: bool,
    /// A short message for the transport bar ("Volume 80%"), and when it goes.
    pub flash: Option<(String, Instant)>,
    browser: Option<String>,
    viewport: Rect,
    /// Areas drawn over the video (popups).
    overlays: Vec<Rect>,
    /// Whether the mini player shows the picture, or only plays the sound.
    pub mini_picture: bool,
    /// Whether the picture shows now.
    picture_shown: bool,
}

impl NowPlaying {
    pub fn start(
        queue: Vec<QueueItem>,
        index: usize,
        browser: Option<String>,
        viewport: Rect,
        settings: DisplaySettings,
        pixels_supported: bool,
    ) -> Self {
        // Pixels saved in a terminal that has them: here, the character mode.
        let mode = if settings.mode == MODE_PIXELS && !pixels_supported {
            settings.text_mode
        } else {
            settings.mode
        };
        let player = Self::spawn(&queue[index], &browser, viewport, mode, settings.gray);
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
            text_mode: settings.text_mode,
            gray: settings.gray,
            pixels_supported,
            flash: None,
            browser,
            viewport,
            overlays: Vec::new(),
            mini_picture: true,
            picture_shown: true,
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
            self.shown_mode(),
            self.gray,
        );
        if !self.overlays.is_empty() {
            self.player.set_overlays(&self.overlays);
        }
        self.apply_volume();
        self.status = self.player.status();
    }

    /// Sets the volume and mute of another player, such as the last one's.
    pub fn set_volume(&mut self, volume: f64, muted: bool) {
        self.volume = volume;
        self.muted = muted;
        self.apply_volume();
    }

    /// Tells a new player the volume.
    fn apply_volume(&self) {
        if self.volume != 100.0 {
            self.player.set_volume(self.volume);
        }
        if self.muted {
            self.player.toggle_mute();
        }
    }

    /// The mode to draw in now. A hidden picture is in a text mode, whose
    /// cells can be covered; real pixels would show.
    fn shown_mode(&self) -> u32 {
        if self.picture_shown {
            self.mode
        } else {
            self.text_mode
        }
    }

    /// Shows or hides the picture; the sound plays on. While hidden, the host
    /// covers the viewport with an overlay.
    pub fn show_picture(&mut self, shown: bool) {
        if shown != self.picture_shown {
            self.picture_shown = shown;
            self.player.set_mode(self.shown_mode());
        }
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

    pub fn overlays(&self) -> &[Rect] {
        &self.overlays
    }

    pub fn set_overlays(&mut self, overlays: Vec<Rect>) {
        self.player.set_overlays(&overlays);
        self.overlays = overlays;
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
        if !self.pixels_supported && self.mode != MODE_PIXELS {
            self.say("Pixels need kitty, Ghostty or WezTerm");
            return;
        }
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
        self.player.set_mode(self.shown_mode());
        self.say(format!("Display: {}", mode_label(mode)));
        self.save_settings();
    }

    pub fn toggle_gray(&mut self) {
        self.gray = !self.gray;
        self.player.set_gray(self.gray);
        self.say(if self.gray { "Grayscale" } else { "Color" });
        self.save_settings();
    }

    fn save_settings(&self) {
        DisplaySettings {
            mode: self.mode,
            text_mode: self.text_mode,
            gray: self.gray,
        }
        .save();
    }

    pub fn stop(&self) {
        self.player.stop();
    }
}
