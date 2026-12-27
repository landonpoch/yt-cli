use color_eyre::eyre::{Result, eyre};
use serde::Deserialize;
use tokio::process::Command;

use super::models::{ChannelInfo, VideoEntry};

#[derive(Debug, Deserialize)]
struct PlaylistResult {
    #[serde(default)]
    entries: Option<Vec<VideoEntry>>,
    // Channel-level metadata (present when fetching channel pages)
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    channel_id: Option<String>,
    #[serde(default)]
    channel_url: Option<String>,
    #[serde(default)]
    channel_follower_count: Option<u64>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    thumbnails: Option<Vec<super::models::Thumbnail>>,
    #[serde(default)]
    uploader_id: Option<String>,
}

impl PlaylistResult {
    fn channel_info(&self) -> Option<ChannelInfo> {
        // Only return channel info if we have a channel name
        self.channel.as_ref()?;
        Some(ChannelInfo {
            channel: self.channel.clone(),
            channel_id: self.channel_id.clone(),
            channel_url: self.channel_url.clone(),
            channel_follower_count: self.channel_follower_count,
            description: self.description.clone(),
            thumbnails: self.thumbnails.clone(),
            uploader_id: self.uploader_id.clone(),
        })
    }
}

pub struct ChannelFetchResult {
    pub videos: Vec<VideoEntry>,
    pub channel_info: Option<ChannelInfo>,
}

fn add_cookie_args(cmd: &mut Command, browser: &Option<String>) {
    if let Some(browser) = browser {
        cmd.args(["--cookies-from-browser", browser]);
    }
}

/// Parse filter keywords from query (e.g. ":hd", ":short") and return (clean_query, sp_param)
fn parse_search_filters(query: &str) -> (String, Option<&'static str>) {
    let filters: &[(&str, &str)] = &[
        (":hd", "EgIgAQ%3D%3D"),
        (":4k", "EgJwAQ%3D%3D"),
        (":live", "EgJAAQ%3D%3D"),
        (":playlist", "EgIQAw%3D%3D"),
        (":playlists", "EgIQAw%3D%3D"),
        (":short", "EgIYAQ%3D%3D"), // under 4 min
        (":long", "EgIYAg%3D%3D"),  // over 20 min
        (":newest", "CAISAhAB"),    // sort by upload date
        (":views", "CAMSAhAB"),     // sort by view count
        (":rating", "CAESAhAB"),    // sort by rating
    ];

    for (keyword, sp) in filters {
        if query.to_lowercase().ends_with(keyword) {
            let clean = query[..query.len() - keyword.len()].trim().to_string();
            return (clean, Some(sp));
        }
    }

    (query.to_string(), None)
}

pub async fn search_videos(
    query: &str,
    count: usize,
    browser: &Option<String>,
) -> Result<Vec<VideoEntry>> {
    let (clean_query, sp_filter) = parse_search_filters(query);

    let mut cmd = Command::new("yt-dlp");

    if let Some(sp) = sp_filter {
        // Use URL-based search with filter parameter
        let encoded_query = clean_query.replace(' ', "+");
        let url = format!("https://www.youtube.com/results?search_query={encoded_query}&sp={sp}");
        let end = count.to_string();
        cmd.args(["-J", "--flat-playlist", "--playlist-end", &end, &url]);
    } else {
        let search_query = format!("ytsearch{count}:{clean_query}");
        cmd.args(["-J", "--flat-playlist", &search_query]);
    }

    add_cookie_args(&mut cmd, browser);

    let output = cmd
        .output()
        .await
        .map_err(|e| eyre!("Failed to run yt-dlp: {e}. Is yt-dlp installed?"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(eyre!("yt-dlp failed: {stderr}"));
    }

    let result: PlaylistResult = serde_json::from_slice(&output.stdout)
        .map_err(|e| eyre!("Failed to parse yt-dlp output: {e}"))?;

    Ok(result.entries.unwrap_or_default())
}

pub async fn fetch_feed(
    url: &str,
    count: usize,
    page: usize,
    browser: &Option<String>,
) -> Result<Vec<VideoEntry>> {
    let start = ((page - 1) * count + 1).to_string();
    let end = (page * count).to_string();

    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "-J",
        "--flat-playlist",
        "--playlist-start",
        &start,
        "--playlist-end",
        &end,
        url,
    ]);
    add_cookie_args(&mut cmd, browser);

    let output = cmd
        .output()
        .await
        .map_err(|e| eyre!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(eyre!("yt-dlp failed: {stderr}"));
    }

    let result: PlaylistResult = serde_json::from_slice(&output.stdout)
        .map_err(|e| eyre!("Failed to parse yt-dlp output: {e}"))?;

    Ok(result.entries.unwrap_or_default())
}

/// YouTube's trending page for games.
const TRENDING_GAMING_URL: &str = "https://www.youtube.com/gaming/trending";
/// "Daily Top Music Videos - United States", kept by YouTube Charts.
const TRENDING_MUSIC_URL: &str =
    "https://www.youtube.com/playlist?list=PL4fGSI1pDJn61unMfmrUSz68RT8IFFnks";

/// Fetch what's popular now. YouTube removed its general trending page, so
/// this alternates between the gaming and music lists that remain. Fails only
/// when neither can be fetched.
pub async fn fetch_trending(
    count: usize,
    page: usize,
    browser: &Option<String>,
) -> Result<Vec<VideoEntry>> {
    // Everything up to this page, so pages stay in step when one list runs out.
    let total = count * page;
    let (gaming, music) = tokio::join!(
        fetch_feed(TRENDING_GAMING_URL, total, 1, browser),
        fetch_feed(TRENDING_MUSIC_URL, total, 1, browser),
    );
    let (gaming, music) = match (gaming, music) {
        (Err(e), Err(_)) => return Err(e),
        (gaming, music) => (gaming.unwrap_or_default(), music.unwrap_or_default()),
    };
    Ok(alternate(gaming, music)
        .into_iter()
        .skip(total - count)
        .take(count)
        .collect())
}

/// Take from each list in turn; once one runs out, the rest of the other follows.
fn alternate<T>(a: Vec<T>, b: Vec<T>) -> Vec<T> {
    let mut mixed = Vec::with_capacity(a.len() + b.len());
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    loop {
        match (a.next(), b.next()) {
            (None, None) => return mixed,
            (x, y) => mixed.extend(x.into_iter().chain(y)),
        }
    }
}

pub async fn fetch_channel_videos(
    channel_url: &str,
    sort_suffix: &str,
    count: usize,
    page: usize,
    browser: &Option<String>,
) -> Result<ChannelFetchResult> {
    // Strip any existing /videos, /playlists, /shorts, /search or query params from base URL
    let base = channel_url
        .split("/videos")
        .next()
        .and_then(|u| u.split("/playlists").next())
        .and_then(|u| u.split("/shorts").next())
        .and_then(|u| u.split("/search").next())
        .unwrap_or(channel_url)
        .trim_end_matches('/');

    // Convert @handle URLs to /channel/UCxxx format for approximate_date support.
    // First do a lightweight fetch to get the channel_id, then use it.
    let base = if base.contains("/@") {
        if let Some(resolved) = resolve_handle_to_channel_url(base, browser).await {
            resolved
        } else {
            base.to_string()
        }
    } else {
        base.to_string()
    };

    let url = format!("{base}{sort_suffix}");
    let start = ((page - 1) * count + 1).to_string();
    let end = (page * count).to_string();

    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "-J",
        "--flat-playlist",
        "--extractor-args",
        "youtubetab:approximate_date",
        "--playlist-start",
        &start,
        "--playlist-end",
        &end,
        &url,
    ]);
    add_cookie_args(&mut cmd, browser);

    let output = cmd
        .output()
        .await
        .map_err(|e| eyre!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(eyre!("yt-dlp failed: {stderr}"));
    }

    let result: PlaylistResult = serde_json::from_slice(&output.stdout)
        .map_err(|e| eyre!("Failed to parse yt-dlp output: {e}"))?;

    let channel_info = result.channel_info();
    Ok(ChannelFetchResult {
        videos: result.entries.unwrap_or_default(),
        channel_info,
    })
}

pub async fn fetch_video_detail(
    video_url: &str,
    browser: &Option<String>,
) -> Result<super::models::VideoDetail> {
    let mut cmd = Command::new("yt-dlp");
    cmd.args(["--dump-json", "--no-playlist", video_url]);
    add_cookie_args(&mut cmd, browser);

    let output = cmd
        .output()
        .await
        .map_err(|e| eyre!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(eyre!("yt-dlp failed: {stderr}"));
    }

    let detail: super::models::VideoDetail = serde_json::from_slice(&output.stdout)
        .map_err(|e| eyre!("Failed to parse yt-dlp output: {e}"))?;

    Ok(detail)
}

/// Resolve a @handle URL to a /channel/UCxxx URL by doing a minimal yt-dlp fetch.
async fn resolve_handle_to_channel_url(
    handle_url: &str,
    browser: &Option<String>,
) -> Option<String> {
    let url = format!("{handle_url}/videos");
    let mut cmd = Command::new("yt-dlp");
    cmd.args(["-J", "--flat-playlist", "--playlist-end", "0", &url]);
    add_cookie_args(&mut cmd, browser);

    let output = cmd.output().await.ok()?;
    if !output.status.success() {
        return None;
    }

    // Extract channel_url from the response
    let v: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let channel_url = v.get("channel_url")?.as_str()?;
    if channel_url.contains("/channel/") {
        Some(channel_url.to_string())
    } else {
        None
    }
}

pub async fn check_dependency(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .await
        .is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_alternate_continues_with_the_longer_list() {
        assert_eq!(alternate(vec![1, 3], vec![2, 4, 5, 6]), [1, 2, 3, 4, 5, 6]);
        assert_eq!(alternate(vec![1, 3, 4], vec![2]), [1, 2, 3, 4]);
        assert_eq!(alternate(Vec::<i32>::new(), vec![]), Vec::<i32>::new());
    }

    /// Needs the network and yt-dlp: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn test_trending_pages_load_and_differ() {
        let first = fetch_trending(10, 1, &None).await.unwrap();
        let second = fetch_trending(10, 2, &None).await.unwrap();
        assert_eq!((first.len(), second.len()), (10, 10));
        for video in first.iter().chain(&second) {
            println!("{:?} | {:?}", video.title, video.channel);
        }
        assert!(second.iter().all(|v| first.iter().all(|f| f.id != v.id)));
    }
}
