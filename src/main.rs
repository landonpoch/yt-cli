mod app;
mod data;
mod event;
mod player;
mod ui;

use clap::Parser;
use color_eyre::eyre::Result;

#[derive(Parser)]
#[command(name = "yt-cli", about = "Browse YouTube from the terminal")]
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
}

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;
    let args = Args::parse();

    // Check dependencies
    let (has_ytdlp, has_tplay, has_mpv, has_vlc) = tokio::join!(
        data::ytdlp::check_dependency("yt-dlp"),
        data::ytdlp::check_dependency("tplay"),
        data::ytdlp::check_dependency("mpv"),
        data::ytdlp::check_dependency("vlc"),
    );
    if !has_ytdlp {
        eprintln!("Error: yt-dlp is required but not found in PATH.");
        eprintln!("Install it: https://github.com/yt-dlp/yt-dlp#installation");
        std::process::exit(1);
    }

    let mut available_players = Vec::new();
    if has_tplay {
        available_players.push(app::PlayerMode::Tplay);
    }
    if has_mpv {
        available_players.push(app::PlayerMode::Mpv);
    }
    if has_vlc {
        available_players.push(app::PlayerMode::Vlc);
    }
    if available_players.is_empty() {
        eprintln!("Error: No video player found. Install at least one of: tplay, mpv, vlc");
        std::process::exit(1);
    }

    // Query terminal image capabilities BEFORE entering alternate screen
    let picker = ratatui_image::picker::Picker::from_query_stdio().ok();

    let mut app = app::App::new(args.results, picker, args.browser, available_players)?;
    let mut terminal = ratatui::init();

    // If a query was provided via CLI, trigger search immediately
    if let Some(query) = args.query {
        app.search_input = query;
        app.trigger_initial_search();
    }

    let result = app.run(&mut terminal).await;
    ratatui::restore();
    print!("\x1b[2J\x1b[H");
    result
}
