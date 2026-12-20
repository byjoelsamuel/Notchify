//! LRCLIB client, ported from x22's `lrclib.ts`.
//!
//! Two lookups: an exact match on title/artist/album/duration, then a looser search if
//! that misses. The URL building and the response picking are kept free of IO so they
//! can be tested without the network, which is most of where the bugs live.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::parse::{parse, LyricLine};

const BASE: &str = "https://lrclib.net/api";

/// How long to wait before trying a song again after a failure, so a track on repeat
/// doesn't hammer the API.
pub const RETRY_MS: u64 = 60_000;

/// Enough history to cover an album without growing without bound.
pub const MAX_CACHE: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SongKey {
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds. Zero when the player doesn't report one, in which case the exact
    /// lookup is skipped, because LRCLIB matches duration strictly.
    pub duration: u64,
}

impl Song {
    pub fn key(&self) -> SongKey {
        SongKey { title: short_title(&self.title), artist: self.artist.to_lowercase() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LyricsState {
    Loading,
    /// Found, with at least one timed line.
    Ready(Vec<LyricLine>),
    /// Looked and found nothing timed. Distinct from an error: retrying won't help.
    None,
    Failed,
}

/// Strips the decoration players add to titles, so "Song (Remastered 2011)" and
/// "Song - Radio Edit" collapse onto one cache key and one lookup.
pub fn short_title(title: &str) -> String {
    let mut out = title;
    if let Some(i) = out.find(" - ") {
        out = &out[..i];
    }
    if let Some(i) = out.find('(') {
        out = &out[..i];
    }
    if let Some(i) = out.find('[') {
        out = &out[..i];
    }
    out.trim().to_lowercase()
}

/// Percent-encodes a query value. Hand-rolled to avoid a dependency for the handful of
/// bytes that actually need escaping here.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

pub fn get_url(song: &Song) -> String {
    format!(
        "{BASE}/get?track_name={}&artist_name={}&album_name={}&duration={}",
        encode(&song.title),
        encode(&song.artist),
        encode(&song.album),
        song.duration
    )
}

pub fn search_url(song: &Song) -> String {
    format!(
        "{BASE}/search?track_name={}&artist_name={}",
        encode(&song.title),
        encode(&song.artist)
    )
}

/// Pulls the synced lyrics out of a response body, which is an object for `/get` and an
/// array for `/search`. Returns None when the response holds nothing timed — including
/// the instrumental case, where LRCLIB answers with a record whose synced field is null.
pub fn pick_synced(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;

    let candidates: Vec<&serde_json::Value> = match &value {
        serde_json::Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };

    for item in candidates {
        if let Some(text) = item.get("syncedLyrics").and_then(|v| v.as_str()) {
            if !text.trim().is_empty() {
                return Some(text.to_string());
            }
        }
    }
    None
}

/// Turns a response body into a state. Kept separate from the fetch so the decision
/// logic is testable.
pub fn state_from_body(body: &str) -> LyricsState {
    match pick_synced(body) {
        Some(text) => {
            let lines = parse(&text);
            if lines.is_empty() {
                LyricsState::None
            } else {
                LyricsState::Ready(lines)
            }
        }
        None => LyricsState::None,
    }
}

/// Drops the oldest entries once the cache outgrows `MAX_CACHE`.
pub fn trim_cache(cache: &mut HashMap<SongKey, LyricsState>, order: &mut Vec<SongKey>) {
    while order.len() > MAX_CACHE {
        let oldest = order.remove(0);
        cache.remove(&oldest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Song {
        Song {
            title: "Bohemian Rhapsody".into(),
            artist: "Queen".into(),
            album: "A Night at the Opera".into(),
            duration: 354,
        }
    }

    #[test]
    fn builds_the_exact_lookup_url() {
        // Pinned against the real endpoint, which this exact query was verified against.
        assert_eq!(
            get_url(&song()),
            "https://lrclib.net/api/get?track_name=Bohemian%20Rhapsody&artist_name=Queen\
             &album_name=A%20Night%20at%20the%20Opera&duration=354"
        );
    }

    #[test]
    fn builds_the_search_url() {
        assert_eq!(
            search_url(&song()),
            "https://lrclib.net/api/search?track_name=Bohemian%20Rhapsody&artist_name=Queen"
        );
    }

    #[test]
    fn encodes_awkward_characters() {
        let s = Song {
            title: "Hello & Goodbye?".into(),
            artist: "A/B".into(),
            album: String::new(),
            duration: 0,
        };
        let url = get_url(&s);
        assert!(url.contains("Hello%20%26%20Goodbye%3F"), "{url}");
        assert!(url.contains("artist_name=A%2FB"), "{url}");
    }

    #[test]
    fn short_title_strips_decoration() {
        assert_eq!(short_title("Song (Remastered 2011)"), "song");
        assert_eq!(short_title("Song - Radio Edit"), "song");
        assert_eq!(short_title("Song [Live]"), "song");
        assert_eq!(short_title("  Plain  "), "plain");
    }

    #[test]
    fn reads_synced_lyrics_from_a_get_response() {
        let body = r#"{"syncedLyrics":"[00:01.00] hello"}"#;
        assert_eq!(pick_synced(body).as_deref(), Some("[00:01.00] hello"));
    }

    #[test]
    fn reads_synced_lyrics_from_a_search_array() {
        let body = r#"[{"syncedLyrics":null},{"syncedLyrics":"[00:02.00] second entry"}]"#;
        assert_eq!(pick_synced(body).as_deref(), Some("[00:02.00] second entry"));
    }

    #[test]
    fn an_instrumental_has_no_synced_lyrics() {
        // LRCLIB answers with a record, not a 404, so a null field must read as "none".
        let body = r#"{"instrumental":true,"syncedLyrics":null,"plainLyrics":""}"#;
        assert_eq!(pick_synced(body), None);
        assert_eq!(state_from_body(body), LyricsState::None);
    }

    #[test]
    fn an_empty_search_result_is_none() {
        assert_eq!(state_from_body("[]"), LyricsState::None);
    }

    #[test]
    fn plain_only_lyrics_count_as_none() {
        // Words but no timings is useless to a notch that scrolls by timestamp.
        let body = r#"{"syncedLyrics":"just words\nno stamps"}"#;
        assert_eq!(state_from_body(body), LyricsState::None);
    }

    #[test]
    fn a_good_body_becomes_ready_lines() {
        let body = r#"{"syncedLyrics":"[00:01.00] one\n[00:02.00] two"}"#;
        match state_from_body(body) {
            LyricsState::Ready(lines) => {
                assert_eq!(lines.len(), 2);
                assert_eq!(lines[0].at_ms, 1_000);
            }
            other => panic!("expected Ready, got {other:?}"),
        }
    }

    #[test]
    fn malformed_json_does_not_panic() {
        assert_eq!(pick_synced("not json at all"), None);
        assert_eq!(state_from_body("{{{"), LyricsState::None);
    }

    #[test]
    fn cache_trims_to_the_limit() {
        let mut cache = HashMap::new();
        let mut order = Vec::new();
        for i in 0..(MAX_CACHE + 5) {
            let k = SongKey { title: format!("t{i}"), artist: "a".into() };
            cache.insert(k.clone(), LyricsState::None);
            order.push(k);
        }
        trim_cache(&mut cache, &mut order);
        assert_eq!(order.len(), MAX_CACHE);
        assert_eq!(cache.len(), MAX_CACHE);
        // The oldest went first.
        assert!(!cache.contains_key(&SongKey { title: "t0".into(), artist: "a".into() }));
    }
}
