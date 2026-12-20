//! Background lyric fetching.
//!
//! The URL building and response decoding already live in `lrclib`, free of IO and
//! tested. This adds the part that cannot be tested without a network: one worker
//! thread, a request channel, and a cache keyed by song.
//!
//! The notch asks for lyrics every frame. The worker exists so that asking is free: a
//! repeat request for a song already known is answered from the cache without touching
//! the network, and a song that failed is not retried until the backoff expires.

use std::collections::HashMap;
use std::io::Read;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use super::lrclib::{
    get_url, search_url, state_from_body, trim_cache, LyricsState, Song, SongKey, MAX_CACHE,
    RETRY_MS,
};

/// Per-request ceiling. LRCLIB is quick; a request that takes longer than this is
/// almost always a dead network, and the worker should get back to serving the cache.
const TIMEOUT: Duration = Duration::from_secs(8);

/// Caps how much of a response is read. Lyrics are kilobytes; anything far larger is a
/// misrouted response or a captive portal, and buffering it would be pointless.
const MAX_BODY: u64 = 1 << 20;

type Cache = HashMap<SongKey, LyricsState>;

pub struct LyricsBridge {
    cache: Arc<Mutex<Cache>>,
    requests: Sender<Song>,
    /// Songs already handed to the worker, so a request is not queued once per frame
    /// while the worker is busy with it.
    inflight: Arc<Mutex<HashMap<SongKey, Instant>>>,
}

impl LyricsBridge {
    pub fn spawn() -> Self {
        let cache: Arc<Mutex<Cache>> = Arc::new(Mutex::new(HashMap::new()));
        let inflight = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = mpsc::channel();

        let worker_cache = Arc::clone(&cache);
        let worker_inflight = Arc::clone(&inflight);
        std::thread::Builder::new()
            .name("notchify-lyrics".into())
            .spawn(move || run(worker_cache, worker_inflight, rx))
            .ok();

        Self { cache, requests: tx, inflight }
    }

    /// The lyrics for `song`, fetching them if this is the first time it has been asked
    /// for. Returns `Loading` while a fetch is outstanding, which is what the UI shows
    /// instead of an empty panel.
    pub fn get(&self, song: &Song) -> LyricsState {
        let key = song.key();

        if let Ok(cache) = self.cache.lock() {
            if let Some(state) = cache.get(&key) {
                // A failure is worth retrying eventually — the network may simply have
                // been down — but not on every frame.
                let stale = matches!(state, LyricsState::Failed);
                if !stale {
                    return state.clone();
                }
            }
        }

        let mut inflight = match self.inflight.lock() {
            Ok(g) => g,
            Err(_) => return LyricsState::Failed,
        };
        match inflight.get(&key) {
            Some(since) if since.elapsed() < Duration::from_millis(RETRY_MS) => {
                LyricsState::Loading
            }
            _ => {
                inflight.insert(key, Instant::now());
                let _ = self.requests.send(song.clone());
                LyricsState::Loading
            }
        }
    }
}

fn run(
    cache: Arc<Mutex<Cache>>,
    inflight: Arc<Mutex<HashMap<SongKey, Instant>>>,
    requests: Receiver<Song>,
) {
    // One agent for the whole session, so TLS sessions and connections are reused
    // across the songs in an album.
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(concat!("notchify/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();

    let mut order: Vec<SongKey> = Vec::new();

    loop {
        let song = match requests.recv() {
            Ok(s) => s,
            // The UI is gone.
            Err(_) => return,
        };

        // Coalesce: skipping through a playlist queues a song per track, and only the
        // most recent few are worth fetching. Drain and keep the last.
        let mut song = song;
        loop {
            match requests.try_recv() {
                Ok(next) => song = next,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        let key = song.key();
        let state = lookup(&agent, &song);

        if let Ok(mut cache) = cache.lock() {
            if !cache.contains_key(&key) {
                order.push(key.clone());
            }
            cache.insert(key.clone(), state);
            trim_cache(&mut cache, &mut order);
            debug_assert!(cache.len() <= MAX_CACHE);
        }
        if let Ok(mut inflight) = inflight.lock() {
            inflight.remove(&key);
        }
    }
}

/// Exact lookup first, then the looser search. The exact endpoint matches on duration,
/// so it is skipped when the player reports none — it would always miss.
fn lookup(agent: &ureq::Agent, song: &Song) -> LyricsState {
    if song.duration > 0 {
        if let Some(body) = fetch(agent, &get_url(song)) {
            let state = state_from_body(&body);
            // A definite "this song has no synced lyrics" is worth keeping. Only fall
            // through to the search when the exact lookup found nothing at all.
            if let LyricsState::Ready(_) = state {
                return state;
            }
        }
    }

    match fetch(agent, &search_url(song)) {
        Some(body) => state_from_body(&body),
        None => LyricsState::Failed,
    }
}

/// Returns the body, or None for any transport-level or HTTP failure. A 404 from
/// LRCLIB means "not in the database", which is not an error worth distinguishing.
fn fetch(agent: &ureq::Agent, url: &str) -> Option<String> {
    let mut response = agent.get(url).call().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut body = String::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_BODY)
        .read_to_string(&mut body)
        .ok()?;
    Some(body)
}
