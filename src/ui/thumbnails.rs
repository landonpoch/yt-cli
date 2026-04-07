use std::collections::HashMap;
use std::path::PathBuf;

use image::ImageReader;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::StatefulWidget;
use ratatui_image::Resize;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;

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

        let dyn_img = match ImageReader::open(&path)
            .ok()
            .and_then(|r| r.decode().ok())
        {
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
                let widget = ratatui_image::StatefulImage::new().resize(Resize::Fit(None));
                widget.render(area, buf, proto);
                true
            }
            _ => false,
        }
    }

    pub fn clear_all(&mut self) {
        self.states.clear();
    }
}
