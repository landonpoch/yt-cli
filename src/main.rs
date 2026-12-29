mod app;
mod clipboard;
mod config;
mod data;
mod download;
mod event;
mod lineup;
mod playback;
mod player;
mod ui;

use clap::Parser;
use color_eyre::eyre::Result;

#[derive(Parser)]
#[command(name = "ytty", version = env!("BUILD_VERSION"), about = "Browse YouTube from the terminal")]
struct Args {
    /// Initial search query
    query: Option<String>,

    /// Number of results per page
    #[arg(short = 'n', long, default_value = "10")]
    results: usize,

    /// Browser to extract cookies from (enables account features: subscriptions, history, etc.)
    /// Supported: chrome, firefox, brave, edge, opera, safari, vivaldi
    #[arg(short, long)]
    browser: Option<String>,

    /// Clear cached data. Options: thumbnails, all
    #[arg(long, value_name = "WHAT")]
    clear_cache: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;
    let args = Args::parse();
    // Formerly yt-cli: bring its folders along.
    config::move_old_folders();
    let config = config::Config::load();

    // Handle --clear-cache before anything else
    if let Some(ref what) = args.clear_cache {
        let cache_dir = config::app_dir(dirs::cache_dir().unwrap_or_default());
        let data_dir = config::app_dir(dirs::data_dir().unwrap_or_default());

        match what.as_str() {
            "thumbnails" => {
                let thumb_dir = cache_dir.join("thumbnails");
                if thumb_dir.exists() {
                    std::fs::remove_dir_all(&thumb_dir)?;
                    println!("Cleared thumbnail cache: {}", thumb_dir.display());
                } else {
                    println!("No thumbnail cache found.");
                }
            }
            "all" => {
                if cache_dir.exists() {
                    std::fs::remove_dir_all(&cache_dir)?;
                    println!("Cleared cache: {}", cache_dir.display());
                }
                if data_dir.exists() {
                    std::fs::remove_dir_all(&data_dir)?;
                    println!("Cleared data: {}", data_dir.display());
                }
                println!("All local data cleared.");
            }
            other => {
                eprintln!("Unknown cache target: '{other}'. Use 'thumbnails' or 'all'.");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    // Check dependencies — use config paths if set, otherwise check PATH
    let mpv_cmd = config.player_cmd("mpv");
    let vlc_cmd = config.player_cmd("vlc");

    let (has_ytdlp, has_mpv, has_vlc) = tokio::join!(
        data::ytdlp::check_dependency("yt-dlp"),
        check_player(&mpv_cmd),
        check_player(&vlc_cmd),
    );
    if !has_ytdlp {
        eprintln!("Error: yt-dlp is required but not found in PATH.");
        eprintln!("Install it: https://github.com/yt-dlp/yt-dlp#installation");
        std::process::exit(1);
    }

    // The built-in terminal player is always there; mpv and vlc are options.
    let mut available_players = vec![app::PlayerMode::Terminal];
    if has_mpv {
        available_players.push(app::PlayerMode::Mpv);
    }
    if has_vlc {
        available_players.push(app::PlayerMode::Vlc);
    }
    // Query terminal image capabilities BEFORE entering alternate screen
    let picker = ratatui_image::picker::Picker::from_query_stdio().ok();

    let mut app = app::App::new(
        args.results,
        picker,
        args.browser,
        available_players,
        config,
    )?;
    let mut terminal = ratatui::init();
    // Clicks and the wheel (hold Shift, or Option in some terminals, to select text).
    crossterm::execute!(std::io::stdout(), crossterm::event::EnableMouseCapture)?;

    // If a query was provided via CLI, trigger search immediately
    if let Some(query) = args.query {
        app.search_input = query;
        app.trigger_initial_search();
    }

    let result = app.run(&mut terminal).await;
    let _ = crossterm::execute!(std::io::stdout(), crossterm::event::DisableMouseCapture);
    ratatui::restore();
    print!("\x1b[2J\x1b[H");
    result
}

/// Check if a player binary exists (either absolute path or in PATH)
async fn check_player(cmd: &str) -> bool {
    if cmd.contains('/') {
        // Absolute path — check if file exists and is executable
        tokio::fs::metadata(cmd)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false)
    } else {
        data::ytdlp::check_dependency(cmd).await
    }
}
