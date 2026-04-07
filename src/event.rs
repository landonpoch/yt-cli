use crate::data::models::{ChannelInfo, VideoDetail, VideoEntry};

pub enum DataResult {
    SearchResults(Vec<VideoEntry>),
    ChannelResults(Vec<VideoEntry>, Option<ChannelInfo>),
    VideoDetail(VideoDetail),
    Error(String),
}
