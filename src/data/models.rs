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
    #[serde(default)]
    pub upload_date: Option<String>,
    #[serde(default)]
    pub timestamp: Option<i64>,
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

/// Parse a date string to unix epoch seconds. Handles:
/// - "20260407" (yt-dlp upload_date)
/// - "2026-04-07" (ISO date)
/// - "2026-04-06T18:37:57+00:00" (ISO datetime from RSS)
fn parse_date_to_epoch(raw: &str) -> Option<i64> {
    let date_str = if raw.len() == 8 && raw.chars().all(|c| c.is_ascii_digit()) {
        format!("{}-{}-{}", &raw[0..4], &raw[4..6], &raw[6..8])
    } else if raw.len() >= 10 {
        raw[..10].to_string()
    } else {
        return None;
    };

    let parts: Vec<&str> = date_str.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let y: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let d: i64 = parts[2].parse().ok()?;

    // Approximate epoch using days (good enough for relative display)
    // Days from year
    let mut days: i64 = 0;
    for year in 1970..y {
        days += if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
            366
        } else {
            365
        };
    }
    // Days from month
    let month_days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let is_leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    for i in 0..(m - 1) as usize {
        days += month_days.get(i).copied().unwrap_or(30) as i64;
        if i == 1 && is_leap {
            days += 1;
        }
    }
    days += d - 1;

    // The time of day, when there is one: "T18:37:57" (RSS times are UTC).
    let mut secs = days * 86400;
    if let Some(time) = raw.get(10..19).and_then(|t| t.strip_prefix('T')) {
        for (part, unit) in time.split(':').zip([3600, 60, 1]) {
            secs += part.parse::<i64>().ok()? * unit;
        }
    }
    Some(secs)
}

impl VideoEntry {
    pub fn is_playlist(&self) -> bool {
        self.id
            .as_deref()
            .is_some_and(|id| id.starts_with("PL") || id.starts_with("UU") || id.starts_with("OL"))
            || self
                .url
                .as_deref()
                .is_some_and(|u| u.contains("playlist?list="))
    }

    pub fn is_channel(&self) -> bool {
        self.id.as_deref().is_some_and(|id| id.starts_with("UC"))
            || self
                .url
                .as_deref()
                .is_some_and(|u| u.contains("/channel/") || u.contains("/@"))
    }

    pub fn is_video(&self) -> bool {
        !self.is_playlist() && !self.is_channel()
    }

    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or("Unknown Title")
    }

    /// When it was published, in seconds since the epoch: from the timestamp,
    /// or else the upload date.
    pub fn published_at(&self) -> Option<i64> {
        self.timestamp
            .or_else(|| parse_date_to_epoch(self.upload_date.as_deref()?))
    }

    pub fn display_date(&self) -> Option<String> {
        let epoch_secs = self.published_at()?;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        let diff_secs = now - epoch_secs;
        if diff_secs < 0 {
            return Some("Just now".to_string());
        }

        let minutes = diff_secs / 60;
        let hours = minutes / 60;
        let days = hours / 24;
        let weeks = days / 7;
        let months = days / 30;
        let years = days / 365;

        Some(if days == 0 {
            "Today".to_string()
        } else if days == 1 {
            "1 day ago".to_string()
        } else if days < 7 {
            format!("{days} days ago")
        } else if weeks == 1 {
            "1 week ago".to_string()
        } else if days < 30 {
            format!("{weeks} weeks ago")
        } else if months == 1 {
            "1 month ago".to_string()
        } else if days < 365 {
            format!("{months} months ago")
        } else if years == 1 {
            "1 year ago".to_string()
        } else {
            format!("{years} years ago")
        })
    }

    pub fn display_channel(&self) -> &str {
        // yt-dlp gives a playlist on a channel's page the text of its link.
        if self.is_playlist()
            && matches!(self.channel.as_deref(), None | Some("View full playlist"))
        {
            return "Playlist";
        }
        if self.is_channel() && self.channel.is_none() {
            return "Channel";
        }
        self.channel.as_deref().unwrap_or("")
    }

    /// Get the best thumbnail URL
    /// Thumbnail URLs to try, best first. Videos: the 1280x720 one (not
    /// every video has it), then the 320x180 one every video has.
    pub fn thumbnail_urls(&self) -> Vec<String> {
        if self.is_video() {
            return self
                .id
                .as_deref()
                .map(|id| {
                    vec![
                        format!("https://i.ytimg.com/vi/{id}/maxresdefault.jpg"),
                        format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
                    ]
                })
                .unwrap_or_default();
        }
        self.playlist_or_channel_thumbnail().into_iter().collect()
    }

    fn playlist_or_channel_thumbnail(&self) -> Option<String> {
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
