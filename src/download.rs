//! Downloads videos, or just their sound as mp3, with yt-dlp, into the
//! directory ytty was started in.

use std::path::Path;
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

/// What a download keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The video, as an mp4.
    Video,
    /// Just the sound, as an mp3.
    Audio,
}

/// A download that's running.
pub struct Download {
    pub url: String,
    pub kind: Kind,
    pub title: String,
    pub progress: Progress,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Starting,
    Percent(f64),
    /// The picture is there; the sound, and putting them together, is quick.
    Finishing,
}

impl Progress {
    /// Takes in a percentage from yt-dlp, which counts up for the picture and
    /// then again for the sound.
    pub fn update(&mut self, percent: f64) {
        *self = match *self {
            Self::Finishing => Self::Finishing,
            Self::Percent(last) if percent < last => Self::Finishing,
            _ => Self::Percent(percent),
        };
    }
}

pub enum DownloadEvent {
    Progress {
        url: String,
        kind: Kind,
        percent: f64,
    },
    /// Done: the file's name, or why it failed.
    Done {
        url: String,
        kind: Kind,
        result: Result<String, String>,
    },
}

/// Starts downloading `url` in the background. It ends with the app; yt-dlp
/// goes on from there when the video is downloaded again.
pub fn start(
    url: String,
    kind: Kind,
    browser: Option<String>,
    events: mpsc::Sender<DownloadEvent>,
) {
    tokio::spawn(async move {
        let result = run(&url, kind, &browser, &events).await;
        let _ = events.send(DownloadEvent::Done { url, kind, result }).await;
    });
}

async fn run(
    url: &str,
    kind: Kind,
    browser: &Option<String>,
    events: &mpsc::Sender<DownloadEvent>,
) -> Result<String, String> {
    let mut command = Command::new("yt-dlp");
    if let Some(browser) = browser {
        command.args(["--cookies-from-browser", browser]);
    }
    match kind {
        // An mp4 that plays everywhere, in the best quality there is of that.
        Kind::Video => command
            .args(["-S", "vcodec:h264,lang,quality,res,fps,hdr:12,acodec:aac"])
            .args(["--merge-output-format", "mp4", "--remux-video", "mp4"]),
        // The best sound there is, made into an mp3 (by FFmpeg) with its title,
        // channel and thumbnail in it, so music players show them.
        Kind::Audio => command
            .args(["-f", "bestaudio/best", "--extract-audio"])
            .args(["--audio-format", "mp3", "--audio-quality", "0"])
            .args(["--embed-metadata", "--embed-thumbnail"]),
    };
    let mut child = command
        .args(["--no-playlist", "--newline", "--progress", "--no-simulate"])
        .args([
            "--progress-template",
            "download:progress %(progress._percent_str)s",
        ])
        .args(["--print", "after_move:saved %(filepath)s"])
        // A live stream would go on until it ends.
        .args(["--match-filters", "!is_live"])
        .args(["-P", ".", "-o", "%(title)s [%(id)s].%(ext)s", "--", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Couldn't run yt-dlp: {e}"))?;

    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let read_errors = async {
        let mut text = Vec::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_end(&mut text).await;
        }
        String::from_utf8_lossy(&text).into_owned()
    };
    let read_output = async {
        let mut saved = None;
        if let Some(stdout) = stdout {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(path) = line.strip_prefix("saved ") {
                    saved = Some(path.to_string());
                } else if let Some(percent) = parse_percent(&line) {
                    let url = url.to_string();
                    let event = DownloadEvent::Progress { url, kind, percent };
                    let _ = events.send(event).await;
                }
            }
        }
        saved
    };
    // Both at once: yt-dlp would wait if either pipe filled up.
    let (saved, errors) = tokio::join!(read_output, read_errors);
    let status = child.wait().await.map_err(|e| e.to_string())?;
    match saved {
        Some(path) if status.success() => Ok(Path::new(&path)
            .file_name()
            .map_or(path.clone(), |name| name.to_string_lossy().into_owned())),
        _ => Err(errors
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("ERROR: "))
            .unwrap_or("nothing to download (is it live?)")
            .to_string()),
    }
}

/// The percentage in a progress line, like "progress  42.5%".
fn parse_percent(line: &str) -> Option<f64> {
    line.strip_prefix("progress ")?
        .trim()
        .strip_suffix('%')?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_percent() {
        assert_eq!(parse_percent("progress  42.5%"), Some(42.5));
        assert_eq!(parse_percent("progress 100.0%"), Some(100.0));
        assert_eq!(parse_percent("progress N/A"), None);
        assert_eq!(parse_percent("saved /tmp/50%"), None);
    }

    #[test]
    fn test_progress_counts_up_once() {
        let mut progress = Progress::Starting;
        progress.update(10.0);
        progress.update(100.0);
        assert_eq!(progress, Progress::Percent(100.0));
        progress.update(3.0);
        progress.update(50.0);
        assert_eq!(progress, Progress::Finishing);
    }
}
