pub mod browse;
pub mod confirm;
pub mod detail;
pub mod help;
pub mod mini;
pub mod player;
pub mod theme;
pub mod thumbnails;
pub mod welcome;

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
