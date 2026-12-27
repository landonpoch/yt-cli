use crate::data::models::VideoEntry;

/// Fetch recent videos from a YouTube channel's RSS feed (no auth required).
/// Returns up to 15 most recent videos.
pub async fn fetch_channel_rss(channel_url: &str) -> Vec<VideoEntry> {
    let channel_id = extract_channel_id(channel_url);
    let feed_url = if let Some(id) = &channel_id {
        format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}")
    } else {
        // Can't build RSS URL without channel ID
        return Vec::new();
    };

    let xml = match reqwest::get(&feed_url).await {
        Ok(resp) => match resp.text().await {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        },
        Err(_) => return Vec::new(),
    };

    parse_rss_feed(&xml, channel_url)
}

/// Fetch recent videos from multiple channels in parallel.
pub async fn fetch_recent_feed(channels: &[(String, String)]) -> Vec<VideoEntry> {
    let futures: Vec<_> = channels
        .iter()
        .map(|(name, url)| {
            let name = name.clone();
            let url = url.clone();
            async move {
                let mut videos = fetch_channel_rss(&url).await;
                // Tag each video with the channel name
                for v in &mut videos {
                    if v.channel.is_none() {
                        v.channel = Some(name.clone());
                    }
                }
                videos
            }
        })
        .collect();

    let results = futures::future::join_all(futures).await;
    let mut all: Vec<VideoEntry> = results.into_iter().flatten().collect();

    // Sort by published date (newest first) — the id contains the video ID,
    // but we stored the publish date in the url field for sorting.
    // Actually, we'll use a simple heuristic: RSS feeds return newest first,
    // so interleave them by position.
    // Better approach: sort by the published timestamp we can extract.
    all.sort_by(|a, b| {
        b.upload_date
            .as_deref()
            .unwrap_or("")
            .cmp(&a.upload_date.as_deref().unwrap_or(""))
    });

    all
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
