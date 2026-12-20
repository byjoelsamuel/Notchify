//! Windows media-session bridge.
//!
//! Anything that registers a System Media Transport Controls session shows up here —
//! Spotify, the browsers, VLC, the lot — so the notch never needs a per-app integration.
//!
//! All of it runs on a background thread. The WinRT calls block, some of them for tens
//! of milliseconds when a player is slow to answer, and doing that on the UI thread
//! would stutter the spring animations. The thread owns the session objects and
//! publishes immutable snapshots; the UI only ever reads a snapshot.

pub mod art;

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use win::MediaBridge;

#[cfg(not(windows))]
mod stub;

#[cfg(not(windows))]
pub use stub::MediaBridge;

use std::time::Instant;

/// What is playing. Separate from the playback state because it changes far less often,
/// and a track change is what invalidates the lyrics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds. Zero when the player reports no duration.
    pub duration_secs: u64,
}

impl Track {
    /// Whether this is a different song from `other`, ignoring position and playback
    /// state. Used to decide when to throw away cached lyrics.
    pub fn is_same_song(&self, other: &Track) -> bool {
        self.title == other.title && self.artist == other.artist
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_empty() && self.artist.is_empty()
    }
}

/// A point-in-time read of the media session.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub track: Option<Track>,
    /// Decoded album art for `track`, shared rather than copied per snapshot.
    pub art: Option<art::SharedArt>,
    pub playing: bool,
    /// Playback position at `sampled_at`, already corrected for how stale the player's
    /// own report was.
    pub position_ms: u64,
    /// When this snapshot was taken, so the UI can extrapolate between polls instead of
    /// showing a position that visibly jumps once a second.
    pub sampled_at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            track: None,
            art: None,
            playing: false,
            position_ms: 0,
            sampled_at: Instant::now(),
            can_next: false,
            can_prev: false,
        }
    }
}

impl Snapshot {
    /// Position extrapolated to now. Polling happens a few times a second; without this
    /// the lyric highlight would step in visible jerks rather than tracking the song.
    pub fn position_now_ms(&self) -> u64 {
        if !self.playing {
            return self.position_ms;
        }
        let elapsed = self.sampled_at.elapsed().as_millis() as u64;
        let pos = self.position_ms + elapsed;
        match &self.track {
            // Don't run past the end of the song while waiting for the next poll.
            Some(t) if t.duration_secs > 0 => pos.min(t.duration_secs * 1_000),
            _ => pos,
        }
    }
}

/// A control the UI can ask for. Deliberately coarse: the notch only ever offers these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TogglePlayPause,
    Next,
    Previous,
    /// Jump to a position in the current track, in milliseconds.
    SeekTo(u64),
}

/// Converts a click on the progress bar into a position.
///
/// `fraction` is where along the bar the click landed. Out-of-range values are clamped
/// rather than rejected: a drag can run past either end of the bar, and refusing those
/// would make the last pixel of a track unseekable.
pub fn seek_target_ms(fraction: f32, duration_secs: u64) -> Option<u64> {
    if duration_secs == 0 || !fraction.is_finite() {
        return None;
    }
    let f = fraction.clamp(0.0, 1.0);
    Some((f as f64 * duration_secs as f64 * 1000.0).round() as u64)
}

/// Turns a finished horizontal drag into a transport command.
///
/// Dragging left moves forward, matching the direction content moves when paging
/// forward. Short drags are nothing: the panel is small and a click that slips a few
/// pixels must not skip the track.
pub fn swipe_command(drag_x: f32, threshold: f32) -> Option<Command> {
    if !drag_x.is_finite() {
        return None;
    }
    let threshold = threshold.max(1.0);
    if drag_x <= -threshold {
        Some(Command::Next)
    } else if drag_x >= threshold {
        Some(Command::Previous)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_swipe_skips_forward() {
        assert_eq!(swipe_command(-60.0, 40.0), Some(Command::Next));
        assert_eq!(swipe_command(60.0, 40.0), Some(Command::Previous));
    }

    #[test]
    fn a_short_drag_is_not_a_swipe() {
        // A click that slips a few pixels must not skip the track.
        assert_eq!(swipe_command(0.0, 40.0), None);
        assert_eq!(swipe_command(-39.0, 40.0), None);
        assert_eq!(swipe_command(39.0, 40.0), None);
        // Exactly at the threshold counts.
        assert_eq!(swipe_command(-40.0, 40.0), Some(Command::Next));
    }

    #[test]
    fn a_non_finite_drag_is_ignored() {
        assert_eq!(swipe_command(f32::NAN, 40.0), None);
    }

    #[test]
    fn a_zero_threshold_cannot_make_every_click_a_swipe() {
        assert_eq!(swipe_command(0.0, 0.0), None);
        assert_eq!(swipe_command(-1.0, 0.0), Some(Command::Next));
    }
    use std::time::Duration;

    fn track(title: &str, artist: &str, secs: u64) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            album: String::new(),
            duration_secs: secs,
        }
    }

    #[test]
    fn seeking_maps_the_bar_to_a_position() {
        assert_eq!(seek_target_ms(0.0, 200), Some(0));
        assert_eq!(seek_target_ms(0.5, 200), Some(100_000));
        assert_eq!(seek_target_ms(1.0, 200), Some(200_000));
    }

    #[test]
    fn seeking_clamps_a_drag_past_the_ends() {
        // A drag can leave the bar on either side; the ends must stay reachable.
        assert_eq!(seek_target_ms(-0.3, 200), Some(0));
        assert_eq!(seek_target_ms(1.4, 200), Some(200_000));
    }

    #[test]
    fn seeking_a_track_with_no_duration_is_refused() {
        // Live streams report no duration, and there is nothing to seek within.
        assert_eq!(seek_target_ms(0.5, 0), None);
    }

    #[test]
    fn seeking_rejects_a_non_finite_fraction() {
        assert_eq!(seek_target_ms(f32::NAN, 200), None);
        assert_eq!(seek_target_ms(f32::INFINITY, 200), None);
    }

    #[test]
    fn same_song_ignores_album_and_duration() {
        let a = Track { album: "X".into(), duration_secs: 100, ..track("T", "A", 100) };
        let b = Track { album: "Y".into(), duration_secs: 200, ..track("T", "A", 200) };
        assert!(a.is_same_song(&b));
        assert!(!a.is_same_song(&track("T2", "A", 100)));
        assert!(!a.is_same_song(&track("T", "A2", 100)));
    }

    #[test]
    fn a_paused_position_does_not_advance() {
        let s = Snapshot {
            track: Some(track("T", "A", 300)),
            playing: false,
            position_ms: 5_000,
            sampled_at: Instant::now() - Duration::from_secs(2),
            ..Default::default()
        };
        assert_eq!(s.position_now_ms(), 5_000);
    }

    #[test]
    fn a_playing_position_extrapolates() {
        let s = Snapshot {
            track: Some(track("T", "A", 300)),
            playing: true,
            position_ms: 5_000,
            sampled_at: Instant::now() - Duration::from_millis(500),
            ..Default::default()
        };
        let p = s.position_now_ms();
        assert!((5_400..=5_700).contains(&p), "extrapolated to {p}");
    }

    #[test]
    fn extrapolation_stops_at_the_end_of_the_song() {
        // Otherwise a stalled poller walks the lyric highlight off the end of the list.
        let s = Snapshot {
            track: Some(track("T", "A", 10)),
            playing: true,
            position_ms: 9_000,
            sampled_at: Instant::now() - Duration::from_secs(30),
            ..Default::default()
        };
        assert_eq!(s.position_now_ms(), 10_000);
    }

    #[test]
    fn extrapolation_without_a_duration_is_unbounded() {
        let s = Snapshot {
            track: Some(track("T", "A", 0)),
            playing: true,
            position_ms: 1_000,
            sampled_at: Instant::now() - Duration::from_millis(500),
            ..Default::default()
        };
        assert!(s.position_now_ms() >= 1_400);
    }
}
