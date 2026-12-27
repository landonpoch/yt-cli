use std::time::Duration;

use color_eyre::eyre::{OptionExt, Result};
use futures::StreamExt;

use crate::data::models::VideoEntry;
use crate::data::ytdlp;

/// How many recent videos to show per channel; the most an RSS feed has.
const VIDEOS_PER_CHANNEL: usize = 15;
/// How many channels to fetch at once.
const CHANNELS_AT_ONCE: usize = 8;

/// Recent videos from every followed channel.
pub struct RecentFeed {
    /// Newest first.
    pub videos: Vec<VideoEntry>,
    /// Names of the channels that couldn't be fetched.
    pub failed: Vec<String>,
}

/// Fetch a channel's recent videos from its RSS feed (no auth required).
async fn fetch_channel_rss(client: &reqwest::Client, channel_url: &str) -> Result<Vec<VideoEntry>> {
    let id = extract_channel_id(channel_url).ok_or_eyre("No channel ID in the URL")?;
    let xml = client
        .get(format!(
            "https://www.youtube.com/feeds/videos.xml?channel_id={id}"
        ))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    Ok(parse_rss_feed(&xml, channel_url))
}

/// Fetch a channel's recent videos: from RSS, which has exact dates, or else
/// with yt-dlp. YouTube's RSS often answers 503, for some channels every time.
async fn fetch_channel_recent(
    client: &reqwest::Client,
    name: &str,
    url: &str,
    browser: &Option<String>,
) -> Result<Vec<VideoEntry>> {
    let mut videos = match fetch_channel_rss(client, url).await {
        Ok(videos) => videos,
        Err(_) => {
            ytdlp::fetch_channel_videos(url, "/videos", VIDEOS_PER_CHANNEL, 1, browser)
                .await?
                .videos
        }
    };
    // Videos listed on a channel's page don't say whose they are.
    for video in &mut videos {
        video.channel.get_or_insert_with(|| name.to_string());
        video.channel_url.get_or_insert_with(|| url.to_string());
    }
    Ok(videos)
}

/// Fetch recent videos from several channels, given as (name, URL).
pub async fn fetch_recent_feed(
    channels: Vec<(String, String)>,
    browser: &Option<String>,
) -> RecentFeed {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default();
    let client = &client;
    let results: Vec<_> = futures::stream::iter(channels)
        .map(|(name, url)| async move {
            let videos = fetch_channel_recent(client, &name, &url, browser).await;
            (name, videos)
        })
        .buffered(CHANNELS_AT_ONCE)
        .collect()
        .await;

    let mut feed = RecentFeed {
        videos: Vec::new(),
        failed: Vec::new(),
    };
    for (name, videos) in results {
        match videos {
            Ok(videos) => feed.videos.extend(videos),
            Err(_) => feed.failed.push(name),
        }
    }
    sort_newest_first(&mut feed.videos);
    feed
}

/// Videos without a date go last.
fn sort_newest_first(videos: &mut [VideoEntry]) {
    videos.sort_by_key(|v| std::cmp::Reverse(v.published_at()));
}

fn extract_channel_id(url: &str) -> Option<String> {
    // Handle https://www.youtube.com/channel/UCxxxxx
    if let Some(idx) = url.find("/channel/") {
        let rest = &url[idx + 9..];
        let id = rest.split('/').next().unwrap_or(rest);
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    // Handle https://www.youtube.com/@handle — we can't get channel ID from this
    // without an extra request. Return None and caller can skip.
    // TODO: could resolve @handle -> channel ID via yt-dlp if needed
    None
}

fn parse_rss_feed(xml: &str, channel_url: &str) -> Vec<VideoEntry> {
    let mut entries = Vec::new();

    // Simple XML parsing — no dependency needed for this structure
    for entry_block in xml.split("<entry>").skip(1) {
        let video_id = extract_tag(entry_block, "yt:videoId");
        let title = extract_tag(entry_block, "title");
        let published = extract_tag(entry_block, "published");
        let channel_name = extract_tag(entry_block, "name");

        let video_id = match video_id {
            Some(id) => id,
            None => continue,
        };

        entries.push(VideoEntry {
            id: Some(video_id.clone()),
            title,
            channel: channel_name,
            channel_url: Some(channel_url.to_string()),
            duration: None,
            view_count: None,
            url: Some(format!("https://www.youtube.com/watch?v={video_id}")),
            webpage_url: Some(format!("https://www.youtube.com/watch?v={video_id}")),
            thumbnails: None,
            live_status: None,
            upload_date: published.clone(),
            timestamp: None,
        });
    }

    entries
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, upload_date: Option<&str>, timestamp: Option<i64>) -> VideoEntry {
        serde_json::from_value(serde_json::json!({
            "id": id, "upload_date": upload_date, "timestamp": timestamp,
        }))
        .unwrap()
    }

    #[test]
    fn test_sort_mixes_rss_and_ytdlp_dates() {
        let mut videos = vec![
            video("undated", None, None),
            video("morning", Some("2026-12-22T08:00:00+00:00"), None),
            // yt-dlp: 2026-12-22 12:00 UTC
            video("noon", Some("20261222"), Some(1797940800)),
            video("evening", Some("2026-12-22T20:12:56+00:00"), None),
            video("day before", Some("20261221"), None),
        ];
        sort_newest_first(&mut videos);
        let ids: Vec<_> = videos.iter().filter_map(|v| v.id.as_deref()).collect();
        assert_eq!(ids, ["evening", "noon", "morning", "day before", "undated"]);
    }

    /// Needs the network and yt-dlp: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn test_feed_has_every_channel() {
        let channels = [
            ("Fireship", "UCsBjURrPoezykLs9EqgamOA"),
            // Their RSS feeds answered 503 every time on 2026-12-27.
            ("GameChops", "UCDVKYPXwdYUQfgA05CkyFSg"),
            ("Oatsngoats", "UC-2FjSTH5Gj1f9uceD4auOw"),
        ]
        .map(|(name, id)| {
            let url = format!("https://www.youtube.com/channel/{id}");
            (name.to_string(), url)
        });
        let feed = fetch_recent_feed(channels.to_vec(), &None).await;
        assert_eq!(feed.failed, Vec::<String>::new());
        for (name, url) in &channels {
            let videos = feed
                .videos
                .iter()
                .filter(|v| v.channel_url.as_ref() == Some(url));
            assert!(videos.count() > 0, "nothing from {name}");
        }
        assert!(feed.videos.iter().all(|v| v.published_at().is_some()));
        assert!(
            feed.videos
                .is_sorted_by_key(|v| std::cmp::Reverse(v.published_at()))
        );
    }
}
