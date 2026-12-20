//! The eframe application: state, the hover state machine, and the frame loop.

use std::time::Instant;

use egui::Context;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::anim::Spring;
use crate::lyrics::fetch::LyricsBridge;
use crate::lyrics::lrclib::{LyricsState, Song};
use crate::media::{Command, MediaBridge, Snapshot, Track};
use crate::notch::layout::Geometry;
use crate::notch::paint;
use crate::platform;

/// Tint applied to the acrylic, 0xAARRGGBB. Mostly alpha: the blur does the work, and
/// a heavy tint makes the panel look like a flat grey box instead of glass.
const ACRYLIC_TINT: u32 = 0x6618_181C;

/// How far outside the collapsed pill the cursor still counts as "reaching for it".
/// Without a little slack the panel is fiddly to open on a high-DPI display.
const HOVER_SLACK: f32 = 6.0;

/// Extra slack once open, so the panel does not snap shut the moment the cursor
/// wanders a pixel past the edge on its way to a button.
const LEAVE_SLACK: f32 = 24.0;

pub struct NotchApp {
    media: MediaBridge,
    lyrics_bridge: LyricsBridge,

    /// 0 collapsed, 1 fully expanded. One spring drives both axes so the panel grows as
    /// a single object rather than two independently-timed edges.
    open: Spring,
    pinned: bool,

    hwnd: Option<isize>,
    /// Last region applied, to avoid a GDI call on every frame when nothing moved.
    last_region: Option<platform::PxRect>,
    acrylic_ok: bool,

    last_frame: Instant,
    /// Re-asserted periodically; full-screen apps can steal the top of the Z-order.
    last_topmost: Instant,

    tray: Option<crate::tray::Tray>,
    geo: Geometry,

    snapshot: Snapshot,
    /// The song the lyrics in hand belong to, so a track change invalidates them.
    lyrics_for: Option<Track>,
    lyrics: LyricsState,
}

impl NotchApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        paint::install_fonts(&cc.egui_ctx);

        Self {
            // A missing tray is survivable — the notch still works, it just cannot be
            // quit from the tray — so this is an Option rather than a hard failure.
            tray: crate::tray::Tray::new(),
            geo: Geometry::for_window(&cc.egui_ctx, None),
            media: MediaBridge::spawn(),
            lyrics_bridge: LyricsBridge::spawn(),
            open: Spring::with_constants(0.0, 210.0, 28.0),
            pinned: false,
            hwnd: None,
            last_region: None,
            acrylic_ok: false,
            last_frame: Instant::now(),
            last_topmost: Instant::now(),
            snapshot: Snapshot::default(),
            lyrics_for: None,
            lyrics: LyricsState::None,
        }
    }

    /// One-time Win32 setup, done on the first frame because the window does not exist
    /// before then.
    fn attach_window(&mut self, frame: &eframe::Frame) {
        if self.hwnd.is_some() {
            return;
        }
        let Ok(handle) = frame.window_handle() else { return };
        let RawWindowHandle::Win32(w) = handle.as_raw() else { return };

        let hwnd = w.hwnd.get();
        platform::make_overlay_window(hwnd);
        self.acrylic_ok = platform::apply_acrylic(hwnd, ACRYLIC_TINT);
        self.hwnd = Some(hwnd);
    }

    /// Decides whether the panel should be open, from the global cursor position.
    ///
    /// Global rather than egui's pointer because the window is clipped to the notch: once
    /// collapsed, egui cannot see a cursor that is merely approaching. The two slack
    /// values give hysteresis, so the panel does not chatter on the boundary.
    fn wants_open(&self, geo: &Geometry) -> bool {
        if self.pinned {
            return true;
        }
        let Some((cx, cy)) = platform::cursor_pos() else {
            return false;
        };
        let expanded_now = self.open.value > 0.02;
        let slack = if expanded_now { LEAVE_SLACK } else { HOVER_SLACK };
        geo.hot_zone(self.open.value, slack).contains(cx as f32, cy as f32)
    }

    fn refresh_media(&mut self) {
        if let Some(s) = self.media.latest() {
            let changed = match (&self.snapshot.track, &s.track) {
                (Some(a), Some(b)) => !a.is_same_song(b),
                (None, None) => false,
                _ => true,
            };
            self.snapshot = s;
            if changed {
                // Drop stale lyrics immediately rather than showing the previous song's
                // words over the new one while the fetch is in flight.
                self.lyrics = LyricsState::Loading;
                self.lyrics_for = None;
            }
        }
    }

    fn refresh_lyrics(&mut self) {
        let Some(track) = self.snapshot.track.clone() else {
            self.lyrics = LyricsState::None;
            self.lyrics_for = None;
            return;
        };

        // Settled answers need no further work. `Loading` is re-asked each frame on
        // purpose: that is how the worker's result gets picked up, and the bridge
        // answers from its cache without touching the network.
        let settled = self.lyrics_for.as_ref().is_some_and(|t| t.is_same_song(&track))
            && !matches!(self.lyrics, LyricsState::Loading);
        if settled {
            return;
        }

        let song = Song {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration: track.duration_secs,
        };
        self.lyrics = self.lyrics_bridge.get(&song);
        self.lyrics_for = Some(track);
    }

    /// Pushes the current shape to the window region, skipping the call when the
    /// rounded-to-pixel rectangle has not moved.
    fn sync_region(&mut self, geo: &Geometry) {
        let Some(hwnd) = self.hwnd else { return };
        let rect = geo.window_region(self.open.value);
        if self.last_region == Some(rect) {
            return;
        }
        platform::clip_to_rounded_rect(hwnd, rect, geo.corner_px(self.open.value));
        self.last_region = Some(rect);
    }
}

impl eframe::App for NotchApp {
    /// Fully transparent, so the acrylic behind the window is what shows through
    /// everywhere the panel does not paint.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    /// State: window attachment, tray, media, lyrics, springs and the window region.
    /// Split from `ui` so that none of it happens mid-paint.
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.attach_window(frame);

        let now = Instant::now();
        let dt_ms = (now - self.last_frame).as_secs_f32() * 1000.0;
        self.last_frame = now;

        if let Some(tray) = &self.tray {
            match tray.poll() {
                Some(crate::tray::TrayAction::Quit) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                Some(crate::tray::TrayAction::TogglePin) => self.pinned = !self.pinned,
                None => {}
            }
        }

        // Full-screen apps and other topmost windows can push the overlay down the
        // Z-order, so topmost is re-asserted rather than set once.
        if self.last_topmost.elapsed().as_secs() >= 2 {
            if let Some(hwnd) = self.hwnd {
                platform::set_topmost(hwnd);
            }
            self.last_topmost = now;
        }

        self.refresh_media();
        self.refresh_lyrics();

        self.geo = Geometry::for_window(ctx, self.hwnd);
        let geo = Geometry { ..self.geo };

        self.open.set_target(if self.wants_open(&geo) { 1.0 } else { 0.0 });
        self.open.step(dt_ms);
        self.sync_region(&geo);

        // Repaint while anything is moving, a few times a second while a song plays so
        // the lyric highlight and progress bar track it, and otherwise twice a second to
        // keep the clock honest. Letting it go idle in between is what keeps the CPU
        // cost of an always-on overlay near zero.
        if !self.open.at_rest() {
            ctx.request_repaint();
        } else if self.open.value > 0.02 && self.snapshot.playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let geo = Geometry { ..self.geo };
        if let Some(cmd) = paint::draw(ui, &geo, self) {
            self.media.send(cmd);
        }
    }
}

// Accessors used by the painting module, kept here so `paint` stays about drawing.
impl NotchApp {
    pub(crate) fn openness(&self) -> f32 {
        self.open.value
    }

    pub(crate) fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub(crate) fn lyrics_state(&self) -> &LyricsState {
        &self.lyrics
    }

    pub(crate) fn pinned(&self) -> bool {
        self.pinned
    }

    pub(crate) fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
    }

    pub(crate) fn acrylic_ok(&self) -> bool {
        self.acrylic_ok
    }
}

/// Commands the painted UI can raise.
pub(crate) type Action = Option<Command>;
