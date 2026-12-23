use color_eyre::eyre::Result;
use crossterm::{execute, terminal};
use std::io::{self, Write};

use crate::app::PlayerMode;
use crate::config::Config;

const LOADING_ART: &[&str] = &[
    r"         ░░░░░░░░░░░░░░░         ",
    r"      ░░░░░░░░░░░░░░░░░░░░░      ",
    r"    ░░░░░░░░░░░░░░░░░░░░░░░░░    ",
    r"   ░░░░░░░░░░░░░░░░░░░░░░░░░░░   ",
    r"  ░░░░░░░░░░░▓▓▓▓▓░░░░░░░░░░░░  ",
    r"  ░░░░░░░░░░▓▓▓▓▓▓▓░░░░░░░░░░░  ",
    r" ░░░░░░░░░░▓▓▓▓▓▓▓▓▓░░░░░░░░░░░ ",
    r" ░░░░░░░░░░▓▓▓▓▓▓▓▓▓░░░░░░░░░░░ ",
    r" ░░░░░░░░░░▓▓▓▓▓▓▓▓▓░░░░░░░░░░░ ",
    r"  ░░░░░░░░░░▓▓▓▓▓▓▓░░░░░░░░░░░  ",
    r"  ░░░░░░░░░░░▓▓▓▓▓░░░░░░░░░░░░  ",
    r"   ░░░░░░░░░░░░░░░░░░░░░░░░░░░   ",
    r"    ░░░░░░░░░░░░░░░░░░░░░░░░░    ",
    r"      ░░░░░░░░░░░░░░░░░░░░░      ",
    r"         ░░░░░░░░░░░░░░░         ",
];

/// Play in terminal (tplay) — suspends TUI, shows loading screen
pub async fn play_terminal(url: &str, title: &str, config: &Config) -> Result<()> {
    terminal::disable_raw_mode()?;
    execute!(io::stdout(), terminal::LeaveAlternateScreen)?;

    // Clear screen and hide cursor
    let (cols, rows) = terminal::size().unwrap_or((80, 24));
    print!("\x1b[2J\x1b[?25l");

    let art_height = LOADING_ART.len() as u16;
    let total_height = art_height + 4;
    let start_row = rows.saturating_sub(total_height) / 2;

    let mut output = String::with_capacity(2048);

    for (i, line) in LOADING_ART.iter().enumerate() {
        let line_width = line.chars().count() as u16;
        let col = cols.saturating_sub(line_width) / 2 + 1;
        let row = start_row + i as u16;
        output.push_str(&format!("\x1b[{row};{col}H\x1b[38;5;240m{line}\x1b[0m"));
    }

    let loading_text = "L O A D I N G . . .";
    let loading_col = cols.saturating_sub(loading_text.len() as u16) / 2 + 1;
    let loading_row = start_row + art_height + 1;
    output.push_str(&format!(
        "\x1b[{loading_row};{loading_col}H\x1b[1;37m{loading_text}\x1b[0m"
    ));

    let max_width = (cols as usize).saturating_sub(4);
    let display_title = if title.len() > max_width {
        format!("{}...", &title[..max_width.saturating_sub(3)])
    } else {
        title.to_string()
    };
    let title_col = cols.saturating_sub(display_title.len() as u16) / 2 + 1;
    let title_row = loading_row + 2;
    output.push_str(&format!(
        "\x1b[{title_row};{title_col}H\x1b[0;90m{display_title}\x1b[0m"
    ));

    print!("{output}");
    let _ = io::stdout().flush();

    let status = tokio::process::Command::new(config.player_cmd("tplay"))
        .arg(url)
        .status()
        .await;

    print!("\x1b[?25h");
    let _ = io::stdout().flush();
    execute!(io::stdout(), terminal::EnterAlternateScreen)?;
    terminal::enable_raw_mode()?;

    if let Err(e) = status {
        return Err(color_eyre::eyre::eyre!(
            "Failed to run tplay: {e}. Is tplay installed?"
        ));
    }

    Ok(())
}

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

/// Play a list of videos in tplay sequentially — terminal mode
pub async fn play_playlist_terminal(urls: &[(String, String)], config: &Config) -> Result<()> {
    terminal::disable_raw_mode()?;
    execute!(io::stdout(), terminal::LeaveAlternateScreen)?;

    for (i, (url, title)) in urls.iter().enumerate() {
        // Show loading screen for each video
        let (cols, rows) = terminal::size().unwrap_or((80, 24));
        print!("\x1b[2J\x1b[?25l");

        let art_height = LOADING_ART.len() as u16;
        let total_height = art_height + 6;
        let start_row = rows.saturating_sub(total_height) / 2;
        let mut output = String::with_capacity(2048);

        for (j, line) in LOADING_ART.iter().enumerate() {
            let line_width = line.chars().count() as u16;
            let col = cols.saturating_sub(line_width) / 2 + 1;
            let row = start_row + j as u16;
            output.push_str(&format!("\x1b[{row};{col}H\x1b[38;5;240m{line}\x1b[0m"));
        }

        let progress = format!("Track {} of {}", i + 1, urls.len());
        let progress_col = cols.saturating_sub(progress.len() as u16) / 2 + 1;
        let progress_row = start_row + art_height + 1;
        output.push_str(&format!(
            "\x1b[{progress_row};{progress_col}H\x1b[1;37m{progress}\x1b[0m"
        ));

        let max_width = (cols as usize).saturating_sub(4);
        let display_title = if title.len() > max_width {
            format!("{}...", &title[..max_width.saturating_sub(3)])
        } else {
            title.clone()
        };
        let title_col = cols.saturating_sub(display_title.len() as u16) / 2 + 1;
        let title_row = progress_row + 2;
        output.push_str(&format!(
            "\x1b[{title_row};{title_col}H\x1b[0;90m{display_title}\x1b[0m"
        ));

        print!("{output}");
        let _ = io::stdout().flush();

        let status = tokio::process::Command::new(config.player_cmd("tplay"))
            .arg(url)
            .status()
            .await;

        // If tplay exited with an error or user quit (non-zero), stop the playlist
        if let Ok(s) = &status {
            if !s.success() {
                break;
            }
        }
    }

    print!("\x1b[?25h");
    let _ = io::stdout().flush();
    execute!(io::stdout(), terminal::EnterAlternateScreen)?;
    terminal::enable_raw_mode()?;

    Ok(())
}

/// Play multiple videos in a GUI player — resolves URLs for VLC, spawns detached
pub async fn play_detached_playlist(urls: &[String], mode: PlayerMode, config: &Config) -> Result<()> {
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
        PlayerMode::Tplay => unreachable!(),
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
        PlayerMode::Tplay => unreachable!(),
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
