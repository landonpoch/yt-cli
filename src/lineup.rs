//! What plays, and in which order: the playlist (the list a video was started
//! from), and the queue of videos the viewer adds. The queue plays first; when
//! it's empty the playlist goes on from where it was.

use std::collections::VecDeque;

use crate::playback::QueueItem;

#[derive(Default)]
pub struct Lineup {
    queue: VecDeque<QueueItem>,
    playlist: Vec<QueueItem>,
    /// The playlist's next video, by index.
    next: usize,
    /// Whether the video playing now came from the queue.
    playing_queued: bool,
}

impl Lineup {
    /// Replaces the playlist, and returns its video `index`, to play now. The
    /// queue stays.
    pub fn start(&mut self, playlist: Vec<QueueItem>, index: usize) -> Option<QueueItem> {
        let item = playlist.get(index).cloned()?;
        self.playlist = playlist;
        self.next = index + 1;
        self.playing_queued = false;
        Some(item)
    }

    /// Moves on: the video to play next.
    pub fn advance(&mut self) -> Option<QueueItem> {
        if let Some(item) = self.queue.pop_front() {
            self.playing_queued = true;
            return Some(item);
        }
        let item = self.playlist.get(self.next).cloned()?;
        self.next += 1;
        self.playing_queued = false;
        Some(item)
    }

    /// Moves back: the playlist's video before this one. From a queued video,
    /// the one that played before the queue.
    pub fn back(&mut self) -> Option<QueueItem> {
        let index = self
            .next
            .checked_sub(if self.playing_queued { 1 } else { 2 })?;
        let item = self.playlist.get(index).cloned()?;
        self.next = index + 1;
        self.playing_queued = false;
        Some(item)
    }

    pub fn has_next(&self) -> bool {
        !self.queue.is_empty() || self.next < self.playlist.len()
    }

    /// The playing video's place in the playlist (from 1), and the playlist's
    /// length. None for a queued video, or one on its own.
    pub fn position(&self) -> Option<(usize, usize)> {
        (!self.playing_queued && self.next > 0 && self.playlist.len() > 1)
            .then_some((self.next, self.playlist.len()))
    }

    pub fn is_playing_queued(&self) -> bool {
        self.playing_queued
    }

    pub fn queue(&self) -> impl ExactSizeIterator<Item = &QueueItem> {
        self.queue.iter()
    }

    /// The rest of the playlist.
    pub fn rest(&self) -> &[QueueItem] {
        self.playlist.get(self.next..).unwrap_or_default()
    }

    pub fn push_front(&mut self, item: QueueItem) {
        self.queue.push_front(item);
    }

    pub fn push_back(&mut self, item: QueueItem) {
        self.queue.push_back(item);
    }

    /// Videos still to play: the queue, then the rest of the playlist. The
    /// methods below count through them in that order.
    pub fn upcoming(&self) -> usize {
        self.queue.len() + self.rest().len()
    }

    /// Takes upcoming video `at` to play now. The queue's others stay; the
    /// playlist goes on from there.
    pub fn take(&mut self, at: usize) -> Option<QueueItem> {
        if at < self.queue.len() {
            self.playing_queued = true;
            return self.queue.remove(at);
        }
        let index = self.next + at - self.queue.len();
        let item = self.playlist.get(index).cloned()?;
        self.next = index + 1;
        self.playing_queued = false;
        Some(item)
    }

    /// Drops upcoming video `at`.
    pub fn remove(&mut self, at: usize) -> Option<QueueItem> {
        if at < self.queue.len() {
            return self.queue.remove(at);
        }
        let index = self.next + at - self.queue.len();
        (index < self.playlist.len()).then(|| self.playlist.remove(index))
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    /// Forgets the playlist. What's playing plays on.
    pub fn clear_playlist(&mut self) {
        self.playlist.clear();
        self.next = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str) -> QueueItem {
        QueueItem {
            url: title.to_string(),
            title: title.to_string(),
            channel: None,
        }
    }

    /// Playing "1" of a playlist of 0 to 3.
    fn lineup() -> Lineup {
        let mut lineup = Lineup::default();
        let playlist = ["0", "1", "2", "3"].map(item).to_vec();
        assert_eq!(lineup.start(playlist, 1).unwrap().title, "1");
        lineup
    }

    /// Everything that plays from here on.
    fn rest(lineup: &mut Lineup) -> Vec<String> {
        std::iter::from_fn(|| lineup.advance())
            .map(|item| item.title)
            .collect()
    }

    #[test]
    fn test_queue_plays_before_the_playlist_goes_on() {
        let mut l = lineup();
        l.push_back(item("a"));
        l.push_back(item("b"));
        l.push_front(item("first"));
        assert_eq!(rest(&mut l), ["first", "a", "b", "2", "3"]);
        assert!(!l.has_next());
    }

    #[test]
    fn test_queue_stays_when_another_playlist_starts() {
        let mut l = lineup();
        l.push_back(item("a"));
        l.start(vec![item("x"), item("y")], 0);
        assert_eq!(rest(&mut l), ["a", "y"]);
    }

    #[test]
    fn test_queue_added_without_a_playlist() {
        let mut l = Lineup::default();
        assert!(!l.has_next());
        l.push_back(item("a"));
        assert_eq!(l.position(), None);
        assert_eq!(rest(&mut l), ["a"]);
        assert!(l.back().is_none());
    }

    #[test]
    fn test_back_from_the_queue_returns_to_the_playlist() {
        let mut l = lineup();
        l.push_back(item("a"));
        l.advance();
        assert!(l.is_playing_queued() && l.position().is_none());
        assert_eq!(l.back().unwrap().title, "1");
        assert_eq!(l.position(), Some((2, 4)));
        assert_eq!(l.back().unwrap().title, "0");
        assert!(l.back().is_none());
        assert_eq!(rest(&mut l), ["1", "2", "3"]);
    }

    #[test]
    fn test_take_and_remove_count_through_queue_then_playlist() {
        let mut l = lineup();
        l.push_back(item("a"));
        l.push_back(item("b"));
        assert_eq!(l.upcoming(), 4);
        assert_eq!(l.remove(2).unwrap().title, "2");
        assert_eq!(l.remove(0).unwrap().title, "a");
        assert!(l.remove(2).is_none() && l.take(2).is_none());
        assert_eq!(l.take(1).unwrap().title, "3");
        assert_eq!(rest(&mut l), ["b"]);
    }

    #[test]
    fn test_clearing_one_leaves_the_other() {
        let mut l = lineup();
        l.push_back(item("a"));
        l.clear_playlist();
        assert_eq!((l.position(), l.upcoming()), (None, 1));
        assert_eq!(rest(&mut l), ["a"]);
        assert!(l.back().is_none());

        let mut l = lineup();
        l.push_back(item("a"));
        l.clear_queue();
        assert_eq!(rest(&mut l), ["2", "3"]);
    }
}
