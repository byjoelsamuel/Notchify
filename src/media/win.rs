//! The WinRT half of the media bridge: one polling thread, two channels.

use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

use super::art::{self, SharedArt};
use super::{Command, Snapshot, Track};

/// How often the session is polled. Four times a second is enough for a position
/// readout that the UI extrapolates between, and cheap enough to leave running.
const POLL: Duration = Duration::from_millis(250);

/// WinRT TimeSpan and DateTime both count 100-nanosecond ticks.
const TICKS_PER_MS: i64 = 10_000;

/// Ceiling on a thumbnail stream. Album art runs to a few hundred kilobytes; a player
/// offering far more is handing over something other than a cover, and decoding it would
/// stall the worker.
const MAX_ART_BYTES: u64 = 8 << 20;

pub struct MediaBridge {
    latest: Arc<Mutex<Option<Snapshot>>>,
    commands: Sender<Command>,
}

impl MediaBridge {
    /// Starts the polling thread. Never fails: if WinRT is unavailable the thread exits
    /// and `latest` simply stays empty, which the UI renders as "no media session".
    pub fn spawn() -> Self {
        let latest = Arc::new(Mutex::new(None));
        let (tx, rx) = mpsc::channel();

        let shared = Arc::clone(&latest);
        std::thread::Builder::new()
            .name("notchify-media".into())
            .spawn(move || run(shared, rx))
            .ok();

        Self { latest, commands: tx }
    }

    pub fn latest(&self) -> Option<Snapshot> {
        self.latest.lock().ok().and_then(|g| g.clone())
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.commands.send(cmd);
    }
}

fn run(latest: Arc<Mutex<Option<Snapshot>>>, commands: Receiver<Command>) {
    unsafe {
        // MTA: this thread does nothing but block on WinRT calls, and an STA would need
        // a message pump we have no reason to run here.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    // The manager is requested once and reused. Re-requesting it every poll is a
    // measurable cost and gains nothing — it tracks session changes itself.
    let mut manager: Option<SessionManager> = None;

    // Art is fetched and decoded only when the song changes: reading the stream and
    // decoding a JPEG four times a second would be most of this thread's cost, for a
    // picture that does not change while a track plays.
    let mut art_for: Option<(String, String)> = None;
    let mut art: Option<SharedArt> = None;

    loop {
        if manager.is_none() {
            manager = SessionManager::RequestAsync().ok().and_then(|op| op.join().ok());
        }

        let session = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());

        // Drain commands before polling, so a click feels immediate rather than waiting
        // out the rest of the poll interval.
        loop {
            match commands.try_recv() {
                Ok(cmd) => {
                    if let Some(s) = session.as_ref() {
                        apply(s, cmd);
                    }
                }
                Err(TryRecvError::Empty) => break,
                // The UI is gone; nothing left to poll for.
                Err(TryRecvError::Disconnected) => return,
            }
        }

        let mut snapshot = session.as_ref().and_then(read_session);

        if let Some(snap) = snapshot.as_mut() {
            let key = snap.track.as_ref().map(|t| (t.title.clone(), t.artist.clone()));
            if key != art_for {
                art_for = key;
                art = match (&art_for, session.as_ref()) {
                    (Some(_), Some(s)) => fetch_art(s),
                    _ => None,
                };
            }
            snap.art = art.clone();
        }

        if let Ok(mut guard) = latest.lock() {
            match snapshot {
                Some(s) => *guard = Some(s),
                // Keep the last known track but mark it stopped, rather than blanking
                // the panel the instant a player briefly drops its session.
                None => {
                    if let Some(prev) = guard.as_mut() {
                        prev.playing = false;
                    }
                }
            }
        }

        std::thread::sleep(POLL);
    }
}

fn apply(session: &Session, cmd: Command) {
    // Each returns an IAsyncOperation<bool>; the bool only says the request was
    // accepted, and there is nothing useful to do when a player declines, so it is
    // dropped rather than surfaced.
    let _ = match cmd {
        Command::TogglePlayPause => session.TryTogglePlayPauseAsync().map(|op| op.join()),
        Command::Next => session.TrySkipNextAsync().map(|op| op.join()),
        Command::Previous => session.TrySkipPreviousAsync().map(|op| op.join()),
        // The API takes 100ns ticks, not milliseconds.
        Command::SeekTo(ms) => {
            session.TryChangePlaybackPositionAsync(ms as i64 * TICKS_PER_MS).map(|op| op.join())
        }
    };
}

/// Current system time in the same 100ns-since-1601 epoch WinRT `DateTime` uses.
fn now_ticks() -> i64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    ((ft.dwHighDateTime as i64) << 32) | (ft.dwLowDateTime as i64)
}

fn read_session(session: &Session) -> Option<Snapshot> {
    let sampled_at = Instant::now();

    let playback = session.GetPlaybackInfo().ok();
    let playing = playback
        .as_ref()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|s| s == PlaybackStatus::Playing)
        .unwrap_or(false);

    let controls = playback.as_ref().and_then(|p| p.Controls().ok());
    let can_next = controls.as_ref().and_then(|c| c.IsNextEnabled().ok()).unwrap_or(false);
    let can_prev = controls.as_ref().and_then(|c| c.IsPreviousEnabled().ok()).unwrap_or(false);

    let timeline = session.GetTimelineProperties().ok();
    let reported_ms = timeline
        .as_ref()
        .and_then(|t| t.Position().ok())
        .map(|p| (p.duration / TICKS_PER_MS).max(0) as u64)
        .unwrap_or(0);

    // Players update the timeline lazily — Spotify in particular can be a second or
    // more behind. LastUpdatedTime says how stale the figure is, so the drift can be
    // added back before the UI extrapolates any further.
    let staleness_ms = timeline
        .as_ref()
        .and_then(|t| t.LastUpdatedTime().ok())
        .map(|t| t.universal_time)
        .filter(|&updated| updated > 0)
        .map(|updated| ((now_ticks() - updated) / TICKS_PER_MS).clamp(0, 10_000) as u64)
        .unwrap_or(0);

    let duration_secs = timeline
        .as_ref()
        .and_then(|t| t.EndTime().ok())
        .map(|e| (e.duration / (TICKS_PER_MS * 1_000)).max(0) as u64)
        .unwrap_or(0);

    // TryGetMediaPropertiesAsync is the slow one, which is why the whole read lives off
    // the UI thread.
    let track = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.join().ok())
        .map(|props| Track {
            title: props.Title().map(|s| s.to_string_lossy()).unwrap_or_default(),
            artist: props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default(),
            album: props.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default(),
            duration_secs,
        })
        .filter(|t| !t.is_empty());

    Some(Snapshot {
        track,
        // Filled in by the poll loop, which owns the cache across iterations.
        art: None,
        playing,
        position_ms: if playing { reported_ms + staleness_ms } else { reported_ms },
        sampled_at,
        can_next,
        can_prev,
    })
}

/// Reads the session's thumbnail and decodes it.
///
/// Every step is allowed to fail quietly: plenty of players advertise a thumbnail and
/// then return an empty stream, a stream of the wrong content type, or nothing at all,
/// and the panel simply draws without art in that case.
fn fetch_art(session: &Session) -> Option<SharedArt> {
    let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let reference: IRandomAccessStreamReference = props.Thumbnail().ok()?;
    let stream = reference.OpenReadAsync().ok()?.join().ok()?;

    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ART_BYTES {
        return None;
    }

    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    if loaded == 0 {
        return None;
    }

    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes).ok()?;

    art::decode(&bytes).map(std::sync::Arc::new)
}
