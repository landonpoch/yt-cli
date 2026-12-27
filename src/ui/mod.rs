pub mod browse;
pub mod confirm;
pub mod detail;
pub mod help;
pub mod mini;
pub mod player;
pub mod queue;
pub mod theme;
pub mod thumbnails;
pub mod welcome;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Columns a 16:9 picture `rows` tall needs, given the terminal's character
/// size in pixels (so it keeps its shape at any font size).
pub fn picture_columns(rows: u16, font: Option<(u16, u16)>) -> u16 {
    let (font_w, font_h) = font.unwrap_or((8, 16));
    (u32::from(rows) * u32::from(font_h) * 16 / 9 / u32::from(font_w.max(1))) as u16
}

pub fn format_view_count(count: u64) -> String {
    if count >= 1_000_000_000 {
        format!("{:.1}B views", count as f64 / 1_000_000_000.0)
    } else if count >= 1_000_000 {
        format!("{:.1}M views", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K views", count as f64 / 1_000.0)
    } else {
        format!("{count} views")
    }
}

pub fn format_duration(seconds: f64) -> String {
    let total = seconds as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Cuts `text` to `width` columns, with an ellipsis when it had to.
pub fn truncate(text: &str, width: usize) -> String {
    if UnicodeWidthStr::width(text) <= width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        // Leave a column for the ellipsis.
        if out.width() + ch.width().unwrap_or(0) + 1 > width {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

/// `text` on up to `max_lines` lines of `width` columns, broken between words;
/// what doesn't fit ends in "…".
pub fn wrap(text: &str, width: usize, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text.trim();
    while lines.len() + 1 < max_lines && rest.width() > width {
        // The last space with everything before it on this line.
        let Some(end) = rest
            .match_indices(' ')
            .map(|(at, _)| at)
            .take_while(|&at| rest[..at].width() <= width)
            .last()
        else {
            // One long word (or a language without spaces).
            break;
        };
        lines.push(rest[..end].trim_end().to_string());
        rest = rest[end..].trim_start();
    }
    lines.push(truncate(rest, width));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wrap_breaks_between_words() {
        assert_eq!(wrap("short", 10, 2), ["short"]);
        assert_eq!(wrap("one two three", 7, 2), ["one two", "three"]);
        assert_eq!(wrap("one two three four", 8, 2), ["one two", "three f…"]);
        assert_eq!(wrap("one two three", 7, 1), ["one tw…"]);
        assert_eq!(wrap("", 7, 2), [""]);
    }

    #[test]
    fn test_wrap_never_exceeds_the_width() {
        for text in [
            "Bach - WTC II Prelude | Net",
            "音楽の動画 とても長いタイトル",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaa b",
        ] {
            for width in 2..30 {
                let lines = wrap(text, width, 2);
                assert!(lines.len() <= 2 && lines.iter().all(|l| l.width() <= width));
            }
        }
    }
}
