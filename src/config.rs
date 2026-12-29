use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The app's name, for its folders.
pub const APP: &str = "ytty";
/// Its name before (yt-cli): folders under it are moved to the new name.
const OLD_APP: &str = "yt-cli";

/// The app's folder under `base` (a config, cache or data folder).
pub fn app_dir(base: PathBuf) -> PathBuf {
    base.join(APP)
}

/// Moves the folders of the app's old name (yt-cli) to its new one, once:
/// settings, player choices, subscriptions, history, saved videos and
/// thumbnails carry over. Nothing happens when the new folder exists.
pub fn move_old_folders() {
    let bases = [
        dirs::home_dir().map(|h| h.join(".config")),
        dirs::data_dir(),
        dirs::cache_dir(),
    ];
    for base in bases.into_iter().flatten() {
        move_folder(&base.join(OLD_APP), &base.join(APP));
    }
}

fn move_folder(old: &Path, new: &Path) {
    if old.is_dir() && !new.exists() {
        let _ = std::fs::rename(old, new);
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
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
        // Use ~/.config/ytty/ on all platforms for developer-friendly location
        app_dir(
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".config"),
        )
        .join("config.json")
    }

    /// Get the command name/path for a player
    pub fn player_cmd(&self, player: &str) -> String {
        match player {
            "mpv" => self.mpv_path.clone().unwrap_or_else(|| "mpv".to_string()),
            "vlc" => self.vlc_path.clone().unwrap_or_else(|| "vlc".to_string()),
            other => other.to_string(),
        }
    }
}
