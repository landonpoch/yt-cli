use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// Override path to tplay binary
    #[serde(default)]
    pub tplay_path: Option<String>,

    /// Override path to mpv binary
    #[serde(default)]
    pub mpv_path: Option<String>,

    /// Override path to vlc binary
    #[serde(default)]
    pub vlc_path: Option<String>,
}

impl Config {
    pub fn load() -> Self {
        let path = Self::config_path();
        if !path.exists() {
            return Self::default();
        }
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn config_path() -> PathBuf {
        // Use ~/.config/yt-cli/ on all platforms for developer-friendly location
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config")
            .join("yt-cli")
            .join("config.json")
    }

    /// Get the command name/path for a player
    pub fn player_cmd(&self, player: &str) -> String {
        match player {
            "tplay" => self.tplay_path.clone().unwrap_or_else(|| "tplay".to_string()),
            "mpv" => self.mpv_path.clone().unwrap_or_else(|| "mpv".to_string()),
            "vlc" => self.vlc_path.clone().unwrap_or_else(|| "vlc".to_string()),
            other => other.to_string(),
        }
    }
}
