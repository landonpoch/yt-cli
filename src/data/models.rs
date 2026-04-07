use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VideoEntry {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub channel_url: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub view_count: Option<u64>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub webpage_url: Option<String>,
    #[serde(default)]
    pub thumbnails: Option<Vec<Thumbnail>>,
    #[serde(default)]
    pub live_status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Thumbnail {
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VideoDetail {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub channel_url: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub view_count: Option<u64>,
    #[serde(default)]
    pub like_count: Option<u64>,
    #[serde(default)]
    pub comment_count: Option<u64>,
    #[serde(default)]
    pub upload_date: Option<String>,
    #[serde(default)]
    pub channel_follower_count: Option<u64>,
    #[serde(default)]
    pub categories: Option<Vec<String>>,
    #[serde(default)]
    pub webpage_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct ChannelInfo {
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub channel_url: Option<String>,
    #[serde(default)]
    pub channel_follower_count: Option<u64>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub thumbnails: Option<Vec<Thumbnail>>,
    #[serde(default)]
    pub uploader_id: Option<String>,
}

impl ChannelInfo {
    /// Get the avatar URL (the square profile picture)
    pub fn avatar_url(&self) -> Option<String> {
        self.thumbnails.as_ref().and_then(|thumbs| {
            // Find the avatar — it's usually the square one or has "avatar" in the id
            // yt-dlp returns thumbnails with id "avatar_uncropped" or square aspect ratio
            thumbs
                .iter()
                .find(|t| t.url.contains("yt3.googleusercontent.com") && !t.url.contains("fcrop"))
                .or_else(|| thumbs.last())
                .map(|t| {
                    // Request a reasonable size
                    if t.url.contains("=s0") {
                        t.url.replace("=s0", "=s176")
                    } else {
                        t.url.clone()
                    }
                })
        })
    }
}

impl VideoDetail {
    pub fn youtube_url(&self) -> Option<String> {
        self.webpage_url.clone().or_else(|| {
            self.id
                .as_deref()
                .map(|id| format!("https://www.youtube.com/watch?v={id}"))
        })
    }

    pub fn format_upload_date(&self) -> String {
        match self.upload_date.as_deref() {
            Some(d) if d.len() == 8 => {
                format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8])
            }
            Some(d) => d.to_string(),
            None => "Unknown".to_string(),
        }
    }
}

impl VideoEntry {
    pub fn is_playlist(&self) -> bool {
        self.id
            .as_deref()
            .is_some_and(|id| id.starts_with("PL") || id.starts_with("UU") || id.starts_with("OL"))
            || self.url.as_deref().is_some_and(|u| u.contains("playlist?list="))
    }

    pub fn is_channel(&self) -> bool {
        self.id
            .as_deref()
            .is_some_and(|id| id.starts_with("UC"))
            || self.url.as_deref().is_some_and(|u| u.contains("/channel/") || u.contains("/@"))
    }

    pub fn is_video(&self) -> bool {
        !self.is_playlist() && !self.is_channel()
    }

    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or("Unknown Title")
    }

    pub fn display_channel(&self) -> &str {
        if self.is_playlist() && self.channel.is_none() {
            return "Playlist";
        }
        if self.is_channel() && self.channel.is_none() {
            return "Channel";
        }
        self.channel.as_deref().unwrap_or("")
    }

    /// Get the best thumbnail URL
    pub fn best_thumbnail_url(&self) -> Option<String> {
        // For regular videos, use the deterministic i.ytimg.com URL
        if self.is_video() {
            return self
                .id
                .as_deref()
                .map(|id| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));
        }
        // For playlists and channels, extract from embedded thumbnails array
        self.thumbnails
            .as_ref()
            .and_then(|thumbs| thumbs.first())
            .map(|t| t.url.clone())
    }

    /// Get the channel URL for browsing into it
    pub fn browse_channel_url(&self) -> Option<String> {
        if let Some(url) = self.channel_url.as_deref() {
            return Some(url.to_string());
        }
        if let Some(url) = self.url.as_deref() {
            if url.contains("/channel/") || url.contains("/@") {
                return Some(url.to_string());
            }
        }
        self.id
            .as_deref()
            .filter(|id| id.starts_with("UC"))
            .map(|id| format!("https://www.youtube.com/channel/{id}"))
    }

    /// Get the playlist URL for browsing into it
    pub fn playlist_url(&self) -> Option<String> {
        if let Some(url) = self.url.as_deref() {
            if url.contains("playlist") {
                return Some(url.to_string());
            }
        }
        self.id
            .as_deref()
            .filter(|id| id.starts_with("PL") || id.starts_with("UU") || id.starts_with("OL"))
            .map(|id| format!("https://www.youtube.com/playlist?list={id}"))
    }

    pub fn youtube_url(&self) -> Option<String> {
        if let Some(url) = self.webpage_url.as_deref() {
            return Some(url.to_string());
        }
        if let Some(url) = self.url.as_deref() {
            if url.contains("youtube.com") || url.contains("youtu.be") {
                return Some(url.to_string());
            }
        }
        self.id
            .as_deref()
            .map(|id| format!("https://www.youtube.com/watch?v={id}"))
    }
}
