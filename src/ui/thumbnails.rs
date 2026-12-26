use std::collections::HashMap;
use std::path::PathBuf;

use image::ImageReader;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::StatefulWidget;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::{FilterType, Resize};

pub enum ThumbnailState {
    Fetching,
    Downloaded(PathBuf),
    Ready(StatefulProtocol),
    Failed,
}

pub struct ThumbnailManager {
    pub picker: Option<Picker>,
    pub states: HashMap<String, ThumbnailState>,
}

impl ThumbnailManager {
    /// Whether the terminal shows images with the kitty graphics protocol
    /// (kitty, Ghostty, WezTerm), which tplay's pixel mode uses.
    pub fn supports_pixels(&self) -> bool {
        self.picker
            .as_ref()
            .is_some_and(|p| p.protocol_type() == ratatui_image::picker::ProtocolType::Kitty)
    }

    pub fn with_picker(picker: Option<Picker>) -> Self {
        Self {
            picker,
            states: HashMap::new(),
        }
    }

    pub fn has_picker(&self) -> bool {
        self.picker.is_some()
    }

    pub fn mark_fetching(&mut self, video_id: &str) {
        self.states
            .insert(video_id.to_string(), ThumbnailState::Fetching);
    }

    pub fn mark_downloaded(&mut self, video_id: &str, path: PathBuf) {
        self.states
            .insert(video_id.to_string(), ThumbnailState::Downloaded(path));
    }

    pub fn mark_failed(&mut self, video_id: &str) {
        self.states
            .insert(video_id.to_string(), ThumbnailState::Failed);
    }

    /// Load a downloaded image and create a StatefulProtocol for it.
    pub fn start_encoding(&mut self, video_id: &str) -> bool {
        let picker = match &self.picker {
            Some(p) => p,
            None => return false,
        };

        let path = match self.states.get(video_id) {
            Some(ThumbnailState::Downloaded(p)) => p.clone(),
            _ => return false,
        };

        let dyn_img = match ImageReader::open(&path).ok().and_then(|r| r.decode().ok()) {
            Some(img) => img,
            None => {
                self.states
                    .insert(video_id.to_string(), ThumbnailState::Failed);
                return false;
            }
        };

        let protocol = picker.new_resize_protocol(dyn_img);
        self.states
            .insert(video_id.to_string(), ThumbnailState::Ready(protocol));
        true
    }

    /// Render a thumbnail into the given area.
    pub fn render(&mut self, video_id: &str, area: Rect, buf: &mut Buffer) -> bool {
        let state = match self.states.get_mut(video_id) {
            Some(s) => s,
            None => return false,
        };

        match state {
            ThumbnailState::Ready(proto) => {
                // Scale (unlike Fit) also enlarges, so the picture fills its
                // space at any font size; smooth filtering keeps it clean.
                let widget = ratatui_image::StatefulImage::new()
                    .resize(Resize::Scale(Some(FilterType::Triangle)));
                widget.render(area, buf, proto);
                true
            }
            _ => false,
        }
    }

    pub fn clear_all(&mut self) {
        self.states.clear();
    }

    /// The terminal's character size in pixels (width, height), if known.
    pub fn font_size(&self) -> Option<(u16, u16)> {
        self.picker.as_ref().map(|p| p.font_size())
    }

    /// Re-reads the character size after a resize (the font may have
    /// changed). Images are encoded for a size in pixels, so when it
    /// changed they're encoded again (from the local copies). Returns
    /// whether it changed.
    pub fn refresh_font_size(&mut self) -> bool {
        let Some(picker) = self.picker.as_ref() else {
            return false;
        };
        let Ok(size) = crossterm::terminal::window_size() else {
            return false;
        };
        if size.width == 0 || size.height == 0 || size.columns == 0 || size.rows == 0 {
            return false;
        }
        let font = (size.width / size.columns, size.height / size.rows);
        if font == picker.font_size() || font.0 == 0 || font.1 == 0 {
            return false;
        }
        let protocol = picker.protocol_type();
        // Keeps the image protocol found at startup; only the size changes.
        #[allow(deprecated)]
        let mut updated = Picker::from_fontsize(font);
        updated.set_protocol_type(protocol);
        self.picker = Some(updated);
        // Re-encode from the downloaded files at the new size.
        self.states.clear();
        true
    }
}
