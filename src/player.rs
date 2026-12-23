use color_eyre::eyre::Result;

use crate::app::PlayerMode;
use crate::config::Config;

/// Resolve a YouTube URL to a direct streaming URL via yt-dlp
async fn resolve_stream_url(url: &str) -> Result<String> {
    let output = tokio::process::Command::new("yt-dlp")
        .args(["-g", "-f", "best", url])
        .output()
        .await
        .map_err(|e| color_eyre::eyre::eyre!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(color_eyre::eyre::eyre!("yt-dlp failed: {stderr}"));
    }

    let stream_url = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();

    if stream_url.is_empty() {
        return Err(color_eyre::eyre::eyre!("yt-dlp returned no stream URL"));
    }

    Ok(stream_url)
}

/// Play multiple videos in a GUI player — resolves URLs for VLC, spawns detached
pub async fn play_detached_playlist(
    urls: &[String],
    mode: PlayerMode,
    config: &Config,
) -> Result<()> {
    let mut resolved: Vec<String> = Vec::new();
    for url in urls.iter().take(50) {
        // Limit to 50 to avoid long resolve times
        match resolve_stream_url(url).await {
            Ok(stream_url) => resolved.push(stream_url),
            Err(_) => continue, // Skip failed resolutions
        }
    }

    if resolved.is_empty() {
        return Err(color_eyre::eyre::eyre!("Could not resolve any video URLs"));
    }

    let (cmd, args): (String, Vec<&str>) = match mode {
        PlayerMode::Vlc => (config.player_cmd("vlc"), vec!["--fullscreen"]),
        PlayerMode::Mpv => (config.player_cmd("mpv"), vec!["--fs", "--no-border"]),
        PlayerMode::Terminal => unreachable!("the built-in player is not a GUI player"),
    };

    let mut command = tokio::process::Command::new(&cmd);
    command
        .args(&args)
        .args(&resolved)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .stdin(std::process::Stdio::null());

    command
        .spawn()
        .map_err(|e| color_eyre::eyre::eyre!("Failed to launch {cmd}: {e}"))?;

    Ok(())
}

/// Play in GUI player (mpv, vlc) — spawns detached, stays in TUI
pub async fn play_detached(url: &str, mode: PlayerMode, config: &Config) -> Result<()> {
    // mpv handles YouTube URLs natively; others need a resolved stream URL
    let play_url = if mode == PlayerMode::Mpv {
        url.to_string()
    } else {
        resolve_stream_url(url).await?
    };

    let (cmd, args): (String, Vec<&str>) = match mode {
        PlayerMode::Mpv => (config.player_cmd("mpv"), vec!["--fs", "--no-border"]),
        PlayerMode::Vlc => (config.player_cmd("vlc"), vec!["--fullscreen"]),
        PlayerMode::Terminal => unreachable!("the built-in player is not a GUI player"),
    };

    let mut command = tokio::process::Command::new(&cmd);
    command
        .args(&args)
        .arg(&play_url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .stdin(std::process::Stdio::null());

    command
        .spawn()
        .map_err(|e| color_eyre::eyre::eyre!("Failed to launch {cmd}: {e}. Is {cmd} installed?"))?;

    Ok(())
}
