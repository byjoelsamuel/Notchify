//! The eframe application: state, the hover state machine, and the frame loop.

use std::time::Instant;

use egui::Context;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::anim::Spring;
use crate::clipboard::ClipboardBridge;
use crate::config::{Config, MonitorChoice};
use crate::dock::Dock;
use crate::hotkey::HotkeyBridge;
use crate::lyrics::fetch::LyricsBridge;
use crate::lyrics::lrclib::{LyricsState, Song};
use crate::media::{Command, MediaBridge, Snapshot, Track};
use crate::notch::layout::Geometry;
use crate::notch::paint;
use crate::notch::settings::Settings;
use crate::ocr::Selection;
use crate::platform::{self, PxRect};
use crate::system::{ScrollSteps, SystemBridge, SystemCommand, SystemState};
use crate::timer::{Durations, Timer};

/// Hotkey slots, in the order `Config::hotkeys` returns them.
const HOTKEY_PANEL: usize = 0;
const HOTKEY_CAPTURE: usize = 1;
const HOTKEY_LAUNCHER: usize = 2;

/// How far a horizontal drag must travel to count as a swipe, in logical points.
const SWIPE_POINTS: f32 = 48.0;

/// What the expanded panel is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelView {
    Media,
    Clipboard,
}

pub struct NotchApp {
    config: Config,

    media: MediaBridge,
    lyrics_bridge: LyricsBridge,
    system: SystemBridge,
    hotkey: HotkeyBridge,
    clipboard: ClipboardBridge,
    dock: Dock,
    selection: Selection,
    launcher: crate::launcher::Launcher,
    /// A recognition in flight. Running it on the UI thread would hitch the overlay for
    /// as long as the engine takes, which on a large region is a visible stutter.
    capture: Option<std::sync::mpsc::Receiver<Option<String>>>,

    /// 0 collapsed, 1 fully expanded. One spring drives both axes so the panel grows as
    /// a single object rather than two independently-timed edges.
    open: Spring,
    pinned: bool,

    hwnd: Option<isize>,
    /// Diagnostics are written once each, not on every frame that retries.
    attach_reported: bool,
    region_reported: bool,
    backdrop_reported: bool,
    /// Last region applied, to avoid a GDI call on every frame when nothing moved.
    last_region: Option<platform::PxRect>,
    acrylic_ok: bool,

    last_frame: Instant,
    /// Re-asserted periodically; full-screen apps can steal the top of the Z-order.
    last_topmost: Instant,

    tray: Option<crate::tray::Tray>,
    settings: Settings,
    geo: Geometry,

    /// Every attached monitor, rescanned periodically rather than per frame.
    monitors: Vec<PxRect>,
    last_monitor_scan: Instant,
    /// The monitor the overlay is currently on. Re-chosen only while collapsed.
    screen: PxRect,

    /// The uploaded cover and the art identity it was built from. egui's `load_texture`
    /// allocates on every call rather than caching by name, so without this the overlay
    /// re-uploads the cover on every frame it paints.
    art_texture: Option<(String, egui::TextureHandle)>,

    /// The refracted backdrop, captured as the panel starts to open.
    ///
    /// Refraction needs to know what is behind the glass, and an always-on-top window
    /// cannot read what the compositor put there, so it has to be captured off the
    /// screen. Captured once per open rather than per frame: the panel is only up for a
    /// few seconds and a capture per frame would be an always-on screen grab.
    backdrop: Option<egui::TextureHandle>,

    system_state: SystemState,
    /// Scroll over the notch adjusts the volume; this turns pixels into wheel notches.
    scroll: ScrollSteps,
    /// Horizontal scroll switches the view. A higher threshold than the volume, so a
    /// diagonal flick on a touchpad does not change the view on the way past.
    scroll_x: ScrollSteps,
    /// Horizontal drag in progress across the panel, in points.
    drag_x: f32,
    /// The volume readout is transient: shown just after a change, then it goes away.
    volume_shown_until: Instant,

    timer: Timer,
    view: PanelView,
    /// Shows a brief confirmation after a clipboard entry is put back.
    copied_until: Instant,

    snapshot: Snapshot,
    /// The song the lyrics in hand belong to, so a track change invalidates them.
    lyrics_for: Option<Track>,
    lyrics: LyricsState,
}

impl NotchApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config) -> Self {
        paint::install_fonts(&cc.egui_ctx);
        // Started before the config is moved into the struct, since the registration
        // needs the parsed combination.
        let hotkey = HotkeyBridge::spawn(&config.hotkeys());
        let timer = Timer::new(config.timer_mode());
        let clipboard = ClipboardBridge::spawn(config.clipboard_entries as usize);
        let dock = Dock::new(&config);

        Self {
            pinned: config.start_pinned,
            settings: Settings::new(&config),
            geo: Geometry::for_screen(&cc.egui_ctx, platform::primary_screen(), &config),
            monitors: platform::monitors(),
            last_monitor_scan: Instant::now(),
            screen: platform::primary_screen(),
            config,
            // A missing tray is survivable — the notch still works, it just cannot be
            // quit from the tray — so this is an Option rather than a hard failure.
            tray: crate::tray::Tray::new(),
            media: MediaBridge::spawn(),
            lyrics_bridge: LyricsBridge::spawn(),
            system: SystemBridge::spawn(),
            hotkey,
            clipboard,
            dock,
            selection: Selection::new(),
            launcher: crate::launcher::Launcher::new(),
            capture: None,
            system_state: SystemState::default(),
            scroll: ScrollSteps::default(),
            scroll_x: ScrollSteps::with_pixels_per_step(90.0),
            drag_x: 0.0,
            volume_shown_until: Instant::now(),
            timer,
            view: PanelView::Media,
            copied_until: Instant::now(),
            open: Spring::with_constants(0.0, 210.0, 28.0),
            hwnd: None,
            attach_reported: false,
            region_reported: false,
            backdrop_reported: false,
            last_region: None,
            acrylic_ok: false,
            last_frame: Instant::now(),
            last_topmost: Instant::now(),
            art_texture: None,
            backdrop: None,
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
        let Ok(handle) = frame.window_handle() else {
            self.report_attach_failure("eframe returned no window handle");
            return;
        };
        let RawWindowHandle::Win32(w) = handle.as_raw() else {
            self.report_attach_failure("the window handle was not a Win32 one");
            return;
        };

        let hwnd = w.hwnd.get();
        platform::make_overlay_window(hwnd);
        self.acrylic_ok = platform::apply_acrylic(hwnd, self.config.acrylic_tint);
        self.hwnd = Some(hwnd);
        crate::diag::diag!(
            "attached hwnd {hwnd:#x}; transparency {}",
            if self.acrylic_ok {
                "on"
            } else {
                "REFUSED by the compositor, so the panel is painted opaque"
            }
        );
    }

    /// Reports a failure to attach, once, however many frames go by without a handle.
    ///
    /// Worth recording because every Win32 effect hangs off this handle: with no
    /// handle there is no shaping and no transparency, and the symptom is a plain
    /// black rectangle that looks identical to the compositor refusing the blur.
    fn report_attach_failure(&mut self, why: &str) {
        if self.attach_reported {
            return;
        }
        self.attach_reported = true;
        crate::diag::diag!("no window handle: {why}; the overlay cannot be shaped");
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
        let slack = if expanded_now { self.config.leave_slack } else { self.config.hover_slack };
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

    fn refresh_system(&mut self) {
        if let Some(s) = self.system.latest() {
            self.system_state = s;
        }
    }

    /// Scrolling over the notch changes the master volume.
    ///
    /// egui only sees the wheel while the cursor is inside the clipped region, which is
    /// the notch itself, so this needs no hit test of its own.
    fn handle_scroll(&mut self, ctx: &Context) {
        // `smooth_scroll_delta` rather than the raw events: egui spreads a wheel notch
        // over a few frames, and the total still comes to the same distance, which is
        // all the accumulator cares about.
        let (delta, delta_x) = ctx.input(|i| (i.smooth_scroll_delta.y, i.smooth_scroll_delta.x));

        // Horizontal first: a tilt wheel and a touchpad both report it, and nothing else
        // over the notch uses it.
        if delta_x != 0.0 {
            let steps = self.scroll_x.feed(delta_x);
            if steps > 0 {
                self.set_view(PanelView::Clipboard);
            } else if steps < 0 {
                self.set_view(PanelView::Media);
            }
        }

        if delta == 0.0 {
            return;
        }
        let steps = self.scroll.feed(delta);
        if steps != 0 {
            self.system.send(SystemCommand::NudgeVolume(steps));
            // The worker's next poll is up to a second away, so move the local figure
            // now; otherwise the readout lags visibly behind the wheel.
            self.system_state.volume.level =
                crate::system::step_volume(self.system_state.volume.level, steps);
            if self.system_state.volume.level > 0.0 {
                self.system_state.volume.muted = false;
            }
            self.show_volume();
            ctx.request_repaint();
        }
    }

    /// Middle-click over the notch mutes and unmutes.
    fn handle_mute_click(&mut self, ctx: &Context) {
        let clicked = ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Middle));
        if !clicked {
            return;
        }
        self.system.send(SystemCommand::ToggleMute);
        self.system_state.volume.muted = !self.system_state.volume.muted;
        self.show_volume();
    }

    /// Reveals the volume readout for a moment.
    fn show_volume(&mut self) {
        self.volume_shown_until = Instant::now() + std::time::Duration::from_millis(1400);
    }

    fn refresh_lyrics(&mut self) {
        if !self.config.show_lyrics {
            self.lyrics = LyricsState::None;
            self.lyrics_for = None;
            return;
        }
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

    /// Runs the region selector while it is up, and copies what it recognises.
    fn pump_capture(&mut self, ctx: &Context) {
        if let Some(region) = self.selection.take_region() {
            let (tx, rx) = std::sync::mpsc::channel();
            // The capture has to happen before the next frame paints, or the selector's
            // own dimming ends up in the screenshot, so it is taken here and only the
            // recognition is handed off.
            let captured = crate::ocr::capture(region);
            std::thread::Builder::new()
                .name("notchify-ocr".into())
                .spawn(move || {
                    let _ = tx.send(captured.and_then(crate::ocr::recognise));
                })
                .ok();
            self.capture = Some(rx);
        }

        if let Some(rx) = &self.capture {
            match rx.try_recv() {
                Ok(result) => {
                    if let Some(text) = result {
                        self.clipboard.set_text(&text);
                        self.copied_until = Instant::now() + std::time::Duration::from_millis(1600);
                        self.set_view(PanelView::Clipboard);
                    }
                    self.capture = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    // Keep the frames coming so the result is picked up promptly.
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.capture = None,
            }
        }

        self.selection.show(ctx);
    }

    /// Shows the settings window while it is open, and applies anything it changed.
    fn pump_settings(&mut self, ctx: &Context) {
        if let Some(next) = self.settings.take_change() {
            self.apply_config(next);
        }
        if self.settings.open {
            let shared = self.settings.shared.clone();
            self.settings.open = crate::notch::settings::show(ctx, &shared);
        }
    }

    /// Adopts an edited config, redoing the Win32 work that depends on its values.
    fn apply_config(&mut self, next: Config) {
        let tint_changed = next.acrylic_tint != self.config.acrylic_tint;
        let hotkey_changed = next.hotkey != self.config.hotkey
            || next.capture_hotkey != self.config.capture_hotkey
            || next.launcher_hotkey != self.config.launcher_hotkey;
        // Only follow the stored pin when the window actually changed it. Otherwise
        // nudging a slider would un-pin a panel the user had pinned from the notch.
        if next.start_pinned != self.config.start_pinned {
            self.pinned = next.start_pinned;
        }
        self.config = next;

        if tint_changed {
            if let Some(hwnd) = self.hwnd {
                self.acrylic_ok = platform::apply_acrylic(hwnd, self.config.acrylic_tint);
            }
        }
        if hotkey_changed {
            let keys = self.config.hotkeys();
            self.hotkey.set(HOTKEY_PANEL, keys[HOTKEY_PANEL]);
            self.hotkey.set(HOTKEY_CAPTURE, keys[HOTKEY_CAPTURE]);
            self.hotkey.set(HOTKEY_LAUNCHER, keys[HOTKEY_LAUNCHER]);
        }
        self.dock.set_config(&self.config);
        // A no-op when the mode has not changed, and a full reset when it has, since a
        // count-up reading left over from a countdown would be nonsense.
        self.timer.set_mode(self.config.timer_mode());
        if let Ok(mut history) = self.clipboard.history().lock() {
            history.set_capacity(self.config.clipboard_entries as usize);
        }
        if !self.config.clipboard_history {
            self.view = PanelView::Media;
        }
        // Geometry is recomputed every frame, but the region is only pushed when the
        // rectangle changes, so a size edit needs the cache invalidated to take effect.
        self.last_region = None;

        // Losing a preference is not worth interrupting the UI over, so a failed write
        // is ignored rather than surfaced.
        let _ = self.config.save();
    }

    /// The monitor the overlay belongs on, per the configured preference.
    fn target_screen(&self) -> PxRect {
        match self.config.monitor {
            MonitorChoice::Primary => platform::primary_screen(),
            MonitorChoice::Cursor => platform::cursor_pos()
                .and_then(|(x, y)| platform::monitor_containing(&self.monitors, x, y))
                // The cursor sits outside every monitor rectangle for a frame or two
                // during a resolution change. Staying put beats jumping to the primary
                // and back.
                .unwrap_or(self.screen),
        }
    }

    /// Keeps the real window where the geometry says it should be.
    ///
    /// Both position and size, in one call: crossing to a display at a different scale
    /// changes how many physical pixels the panel needs as well as where it sits.
    fn sync_window_rect(&mut self, geo: &Geometry) {
        let Some(hwnd) = self.hwnd else { return };
        let Some(actual) = platform::window_rect(hwnd) else { return };
        if !actual.differs_from(geo.window) {
            return;
        }
        platform::set_window_rect(hwnd, geo.window);
        // The region is relative to the window, so it has to be reapplied after a move.
        self.last_region = None;
    }

    /// Pushes the current shape to the window region, skipping the call when the
    /// rounded-to-pixel rectangle has not moved.
    fn sync_region(&mut self, geo: &Geometry) {
        let Some(hwnd) = self.hwnd else { return };
        let rect = geo.window_region(self.open.value);
        if self.last_region == Some(rect) {
            return;
        }
        let shaped = platform::clip_to_rounded_rect(hwnd, rect, geo.corner_px(self.open.value));
        if !self.region_reported {
            self.region_reported = true;
            crate::diag::diag!(
                "first shape {}x{} at {},{} (scale {:.2}): {}",
                rect.w,
                rect.h,
                rect.x,
                rect.y,
                geo.scale,
                if shaped { "applied" } else { "REFUSED, so the whole window stays visible" }
            );
        }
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
                Some(crate::tray::TrayAction::TogglePin) => self.toggle_pin(),
                Some(crate::tray::TrayAction::OpenSettings) => {
                    let config = self.config.clone();
                    self.settings.open_with(&config);
                }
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

        if self.hotkey.pressed(HOTKEY_PANEL) {
            self.toggle_pin();
        }
        if self.hotkey.pressed(HOTKEY_CAPTURE) {
            self.selection.begin();
        }
        if self.config.show_launcher && self.hotkey.pressed(HOTKEY_LAUNCHER) {
            self.launcher.begin();
        }
        self.launcher.show(ctx);
        self.pump_capture(ctx);
        self.pump_settings(ctx);
        if self.config.show_dock {
            self.dock.show(ctx);
            // Pinning happens in the dock's own viewport, but the app owns the config
            // and would otherwise write its copy back over the change.
            if let Some(pins) = self.dock.take_pins() {
                self.config.dock_pinned = pins;
                let _ = self.config.save();
            }
        }

        // The timer takes the same delta as the springs. A dropped frame or a long idle
        // costs it nothing, which is the whole reason it is driven this way.
        self.timer.advance(f64::from(dt_ms) / 1000.0, &self.config.durations());

        self.refresh_media();
        self.refresh_system();
        self.refresh_lyrics();
        self.handle_scroll(ctx);
        self.handle_mute_click(ctx);

        // Display changes are not watched for, so the monitor list is rescanned on the
        // same slow cadence as the topmost re-assert.
        if self.last_monitor_scan.elapsed().as_secs() >= 2 {
            self.monitors = platform::monitors();
            self.last_monitor_scan = now;
        }
        // Only while the panel is shut: moving an open panel to another monitor mid-hover
        // would yank it out from under the cursor.
        if self.open.value <= 0.02 {
            self.screen = self.target_screen();
        }

        self.geo = Geometry::for_screen(ctx, self.screen, &self.config);
        let geo = Geometry { ..self.geo };

        let wants_open = self.wants_open(&geo);
        // Grab the backdrop on the way open, while the panel is still only the collapsed
        // pill: capturing once it has grown would photograph the panel's own glass and
        // refract that, which is a mirror facing a mirror.
        if wants_open && self.open.value <= 0.02 {
            self.capture_backdrop(ctx, &geo);
        } else if !wants_open && self.open.at_rest() {
            // Let the texture go once the panel is shut, rather than holding a
            // screen-sized image for the rest of the session.
            self.backdrop = None;
        }
        self.open.set_target(if wants_open { 1.0 } else { 0.0 });
        self.open.step(dt_ms);
        self.sync_window_rect(&geo);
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
        // Remember the pin, so a panel left open comes back open. Save failures are
        // ignored: losing a preference is not worth interrupting the UI over.
        if self.config.start_pinned != self.pinned {
            self.config.start_pinned = self.pinned;
            let _ = self.config.save();
        }
    }

    pub(crate) fn system_state(&self) -> &SystemState {
        &self.system_state
    }

    /// Whether the volume readout should be showing, which it does only for a moment
    /// after the wheel is turned rather than permanently taking up panel width.
    pub(crate) fn volume_visible(&self) -> bool {
        Instant::now() < self.volume_shown_until
    }

    pub(crate) fn timer(&self) -> &Timer {
        &self.timer
    }

    pub(crate) fn durations(&self) -> Durations {
        self.config.durations()
    }

    pub(crate) fn timer_toggle(&mut self) {
        self.timer.toggle();
    }

    /// Secondary click: skip to the next phase while running, reset while stopped.
    pub(crate) fn timer_secondary(&mut self) {
        if self.timer.running {
            let durations = self.config.durations();
            self.timer.skip(&durations);
        } else {
            self.timer.reset();
        }
    }

    /// Opens the launcher window.
    pub(crate) fn open_launcher(&mut self) {
        self.launcher.begin();
    }

    pub(crate) fn view(&self) -> PanelView {
        self.view
    }

    /// Selects a view directly. Ignored when the clipboard is off and the clipboard view
    /// is asked for, since there would be nothing to show.
    pub(crate) fn set_view(&mut self, view: PanelView) {
        if view == PanelView::Clipboard && !self.config.clipboard_history {
            return;
        }
        self.view = view;
    }

    /// Accumulates a horizontal drag across the panel.
    pub(crate) fn add_drag(&mut self, dx: f32) {
        if dx.is_finite() {
            self.drag_x += dx;
        }
    }

    /// Converts the finished drag into a transport command, if it went far enough.
    pub(crate) fn take_swipe(&mut self) -> Option<Command> {
        let dx = std::mem::take(&mut self.drag_x);
        crate::media::swipe_command(dx, SWIPE_POINTS)
    }

    /// Switches between the media and clipboard views, if the clipboard is enabled.
    pub(crate) fn toggle_view(&mut self) {
        if !self.config.clipboard_history {
            self.view = PanelView::Media;
            return;
        }
        self.view = match self.view {
            PanelView::Media => PanelView::Clipboard,
            PanelView::Clipboard => PanelView::Media,
        };
    }

    /// The clipboard previews, newest first, as owned strings.
    ///
    /// Copied out rather than borrowed: the history is behind a mutex shared with the
    /// watcher thread, and holding that lock across a paint would let a clipboard update
    /// stall a frame.
    pub(crate) fn clipboard_previews(&self, limit: usize) -> Vec<String> {
        let Ok(history) = self.clipboard.history().lock() else { return Vec::new() };
        if history.is_empty() {
            return Vec::new();
        }
        history.entries().take(limit).map(|e| e.preview.clone()).collect()
    }

    /// Puts an entry back on the clipboard.
    pub(crate) fn copy_entry(&mut self, index: usize) {
        let text = {
            let Ok(history) = self.clipboard.history().lock() else { return };
            history.get(index).map(|e| e.text.clone())
        };
        if let Some(text) = text {
            self.clipboard.set_text(&text);
            self.copied_until = Instant::now() + std::time::Duration::from_millis(1200);
        }
    }

    /// How many entries the history holds, which can exceed the rows on screen.
    pub(crate) fn clipboard_count(&self) -> usize {
        self.clipboard.history().lock().map(|h| h.len()).unwrap_or(0)
    }

    pub(crate) fn clipboard_clear(&mut self) {
        if let Ok(mut history) = self.clipboard.history().lock() {
            history.clear();
        }
    }

    pub(crate) fn just_copied(&self) -> bool {
        Instant::now() < self.copied_until
    }

    /// Captures what is behind the panel and bends it through the glass edge.
    ///
    /// Failure is silent and leaves `backdrop` as it was: the panel simply shows the
    /// compositor's acrylic with no refraction, which is how it looked before this
    /// existed, and an overlay must not fall over because a screen grab was refused.
    #[cfg(windows)]
    fn capture_backdrop(&mut self, ctx: &Context, geo: &Geometry) {
        let panel = geo.panel_rect(1.0);
        let scale = ctx.pixels_per_point().max(0.5);
        // Relative to the *window*, not the monitor. The window is only as wide as the
        // expanded panel and is itself centred on the monitor, so `panel_rect` hands back
        // a rect starting at zero: adding the monitor origin captured the top-left corner
        // of the desktop instead of what is actually behind the glass.
        let region = platform::PxRect::new(
            geo.window.x + (panel.left() * scale).round() as i32,
            geo.window.y + (panel.top() * scale).round() as i32,
            (panel.width() * scale).round() as i32,
            (panel.height() * scale).round() as i32,
        );
        let captured = crate::ocr::capture(region);
        if !self.backdrop_reported {
            self.backdrop_reported = true;
            crate::diag::diag!(
                "backdrop {}x{} at {},{}: {}",
                region.w,
                region.h,
                region.x,
                region.y,
                match &captured {
                    Some(_) => "captured",
                    None => "REFUSED, so the glass shows no refraction",
                }
            );
        }
        let Some((width, height, mut pixels)) = captured else { return };

        // `BitBlt` hands back BGRA; egui wants RGBA, and a swap missed here shows up as a
        // blue desktop refracting orange rather than as anything obviously broken.
        let (chunks, _) = pixels.as_chunks_mut::<4>();
        for pixel in chunks {
            pixel.swap(0, 2);
        }

        let refracted = crate::glass::refract(
            &pixels,
            width as usize,
            height as usize,
            // Physical pixels, because the capture is: `corner_px` already applies the
            // scale, so mixing in logical points here would bend a high-DPI panel by a
            // fraction of the width it should.
            geo.corner_px(1.0) as f32,
            crate::glass::REFRACTION_STRENGTH * scale,
        );
        if refracted.is_empty() {
            return;
        }
        let image =
            egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &refracted);
        self.backdrop =
            Some(ctx.load_texture("notch-backdrop", image, egui::TextureOptions::LINEAR));
    }

    /// The refracted backdrop, if one was captured.
    pub(crate) fn backdrop(&self) -> Option<&egui::TextureHandle> {
        self.backdrop.as_ref()
    }

    pub(crate) fn acrylic_ok(&self) -> bool {
        self.acrylic_ok
    }

    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    /// The texture for the current cover, uploading it only when the art changes.
    pub(crate) fn art_texture(&mut self, ctx: &Context) -> Option<egui::TextureId> {
        let art = self.snapshot.art.clone()?;
        let key = crate::media::art::identity(&art);

        if self.art_texture.as_ref().is_none_or(|(k, _)| k != &key) {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [art.width as usize, art.height as usize],
                &art.rgba,
            );
            let handle =
                ctx.load_texture(format!("notch-art-{key}"), image, egui::TextureOptions::LINEAR);
            self.art_texture = Some((key, handle));
        }

        self.art_texture.as_ref().map(|(_, h)| h.id())
    }
}

/// Commands the painted UI can raise.
pub(crate) type Action = Option<Command>;
