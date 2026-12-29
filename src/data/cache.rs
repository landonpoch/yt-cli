use std::path::PathBuf;

use color_eyre::eyre::{Result, eyre};
use serde::{Deserialize, Serialize};

use super::models::VideoEntry;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedChannel {
    pub name: String,
    pub url: String,
}

pub struct Cache {
    pub thumbnail_dir: PathBuf,
    data_dir: PathBuf,
}

impl Cache {
    pub fn new() -> Result<Self> {
        let cache_dir = dirs::cache_dir().ok_or_else(|| eyre!("Could not find cache directory"))?;
        let thumbnail_dir = crate::config::app_dir(cache_dir).join("thumbnails");
        std::fs::create_dir_all(&thumbnail_dir)?;

        let data_dir = crate::config::app_dir(
            dirs::data_dir().ok_or_else(|| eyre!("Could not find data directory"))?,
        );
        std::fs::create_dir_all(&data_dir)?;

        Ok(Self {
            thumbnail_dir,
            data_dir,
        })
    }

    // --- Saved videos ---

    fn saved_path(&self) -> PathBuf {
        self.data_dir.join("saved.json")
    }

    /// Saved playlists only, without the videos.
    pub fn load_saved_playlists(&self) -> Vec<VideoEntry> {
        let mut saved = self.load_saved();
        saved.retain(VideoEntry::is_playlist);
        saved
    }

    /// Saved videos only, without the playlists.
    pub fn load_saved_videos(&self) -> Vec<VideoEntry> {
        let mut saved = self.load_saved();
        saved.retain(|v| !v.is_playlist());
        saved
    }

    /// Everything saved with `s`: videos and playlists.
    fn load_saved(&self) -> Vec<VideoEntry> {
        let path = self.saved_path();
        if !path.exists() {
            return Vec::new();
        }
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_video(&self, video: &VideoEntry) {
        let mut saved = self.load_saved();
        // Don't duplicate
        let dominated_id = video.id.as_deref().unwrap_or("");
        if !dominated_id.is_empty() && saved.iter().any(|v| v.id.as_deref() == Some(dominated_id)) {
            return;
        }
        saved.push(video.clone());
        if let Ok(json) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::write(self.saved_path(), json);
        }
    }

    pub fn unsave_video(&self, video_id: &str) {
        let mut saved = self.load_saved();
        saved.retain(|v| v.id.as_deref() != Some(video_id));
        if let Ok(json) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::write(self.saved_path(), json);
        }
    }

    pub fn is_saved(&self, video_id: &str) -> bool {
        self.load_saved()
            .iter()
            .any(|v| v.id.as_deref() == Some(video_id))
    }

    // --- Saved channels ---

    fn channels_path(&self) -> PathBuf {
        self.data_dir.join("channels.json")
    }

    pub fn load_saved_channels(&self) -> Vec<SavedChannel> {
        let path = self.channels_path();
        if !path.exists() {
            return Vec::new();
        }
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_channel(&self, channel: &SavedChannel) {
        let mut saved = self.load_saved_channels();
        if saved.iter().any(|c| c.url == channel.url) {
            return;
        }
        saved.push(channel.clone());
        if let Ok(json) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::write(self.channels_path(), json);
        }
    }

    pub fn unsave_channel(&self, url: &str) {
        let mut saved = self.load_saved_channels();
        saved.retain(|c| c.url != url);
        if let Ok(json) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::write(self.channels_path(), json);
        }
    }

    pub fn is_channel_saved(&self, url: &str) -> bool {
        self.load_saved_channels().iter().any(|c| c.url == url)
    }

    // --- Search history ---

    fn history_path(&self) -> PathBuf {
        self.data_dir.join("history.json")
    }

    pub fn load_search_history(&self) -> Vec<String> {
        let path = self.history_path();
        if !path.exists() {
            return Vec::new();
        }
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn add_search_history(&self, query: &str) {
        let mut history = self.load_search_history();
        // Remove duplicate if exists, then push to front
        history.retain(|q| q != query);
        history.insert(0, query.to_string());
        // Keep last 100
        history.truncate(100);
        if let Ok(json) = serde_json::to_string_pretty(&history) {
            let _ = std::fs::write(self.history_path(), json);
        }
    }
}
