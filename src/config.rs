//! Settings, loaded from and saved to a JSON file.
//!
//! Portable on purpose: the parsing, the clamping and the fallback behaviour are where
//! the bugs are, and all of it is testable without Windows. Only `config_dir` knows
//! where the file actually lives.
//!
//! A bad config must never stop the notch from starting. Every failure path — missing
//! file, unreadable file, malformed JSON, nonsense values — resolves to a working
//! default, because the alternative is an overlay that silently does not appear and
//! gives the user nothing to debug with.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Written into the file so a future version can migrate rather than guess.
pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MonitorChoice {
    /// The monitor the cursor is on, re-evaluated as it moves.
    Cursor,
    /// Windows' primary monitor.
    #[default]
    Primary,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,

    // Behaviour
    pub start_pinned: bool,
    pub clock_24h: bool,
    pub show_seconds: bool,
    pub monitor: MonitorChoice,
    /// A combination such as `Alt+Space`, or empty for no hotkey. Stored as text so the
    /// file stays readable and a bad entry degrades to "no hotkey" rather than a
    /// refusal to load.
    pub hotkey: String,
    /// Combination that starts a screen-region text capture, or empty for none.
    pub capture_hotkey: String,
    pub launcher_hotkey: String,
    pub show_launcher: bool,

    // Panel content
    pub show_lyrics: bool,
    pub show_album_art: bool,
    /// Tint the panel from the album art's dominant colour.
    pub tint_from_art: bool,
    pub show_timer: bool,
    pub show_dock: bool,
    pub clipboard_history: bool,
    /// How many clipboard entries to keep.
    pub clipboard_entries: u32,
    /// Count up with no phases instead of running a Pomodoro.
    pub stopwatch: bool,

    // Pomodoro, in minutes
    pub work_minutes: f32,
    pub break_minutes: f32,
    pub long_break_minutes: f32,
    /// Work phases between long breaks.
    pub cycles_per_long_break: u32,

    // Geometry, in logical points
    pub collapsed_width: f32,
    pub collapsed_height: f32,
    pub expanded_width: f32,
    pub expanded_height: f32,
    /// How far outside the collapsed pill still counts as reaching for it.
    pub hover_slack: f32,
    /// Extra slack once open, so the panel does not shut on the way to a button.
    pub leave_slack: f32,

    // Dock, in logical points
    pub dock_icon_size: f32,
    pub dock_magnify: f32,
    pub dock_gap: f32,
    /// How far along the dock the magnification reaches.
    pub dock_radius: f32,
    /// Pinned applications, as full paths to their executables, in the order they
    /// appear. Paths rather than names so a pinned application that is not running can
    /// still be launched and still has an icon to read.
    pub dock_pinned: Vec<String>,

    // Appearance, 0xAARRGGBB
    pub acrylic_tint: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            start_pinned: false,
            clock_24h: true,
            show_seconds: false,
            monitor: MonitorChoice::Primary,
            hotkey: "Alt+Space".into(),
            // Deliberately obscure: a global hotkey takes the combination away from
            // every application, and Ctrl+Shift+T reopens a closed tab in every browser.
            capture_hotkey: "Ctrl+Alt+O".into(),
            // Ctrl+Space is taken by IME switching on a lot of machines, and Alt+Space
            // already opens the panel, so the launcher gets its own combination.
            launcher_hotkey: "Ctrl+Alt+Space".into(),
            show_launcher: true,
            show_lyrics: true,
            show_album_art: true,
            tint_from_art: true,
            show_timer: true,
            show_dock: true,
            clipboard_history: true,
            clipboard_entries: 20,
            stopwatch: false,
            work_minutes: 25.0,
            break_minutes: 5.0,
            long_break_minutes: 15.0,
            cycles_per_long_break: 4,
            collapsed_width: 190.0,
            collapsed_height: 32.0,
            expanded_width: 520.0,
            expanded_height: 184.0,
            hover_slack: 6.0,
            leave_slack: 24.0,
            dock_icon_size: 44.0,
            dock_magnify: 22.0,
            dock_gap: 8.0,
            dock_radius: 120.0,
            dock_pinned: Vec::new(),
            acrylic_tint: 0x6618_181C,
        }
    }
}

/// Bounds for the geometry fields. A panel wider than any monitor, or one pixel tall,
/// is unreachable with a cursor and leaves no way back except editing the file blind.
/// Geometry bounds, exported so a settings UI can offer the same range the loader
/// enforces rather than a second opinion about what is sensible.
pub const COLLAPSED_W: (f32, f32) = (MIN_COLLAPSED.0, MAX_COLLAPSED.0);
pub const COLLAPSED_H: (f32, f32) = (MIN_COLLAPSED.1, MAX_COLLAPSED.1);
pub const EXPANDED_W: (f32, f32) = (MIN_EXPANDED.0, MAX_EXPANDED.0);
pub const EXPANDED_H: (f32, f32) = (MIN_EXPANDED.1, MAX_EXPANDED.1);

const MIN_COLLAPSED: (f32, f32) = (80.0, 16.0);
const MAX_COLLAPSED: (f32, f32) = (600.0, 80.0);
const MIN_EXPANDED: (f32, f32) = (240.0, 80.0);
const MAX_EXPANDED: (f32, f32) = (1400.0, 600.0);

impl Config {
    /// Forces every field into a range the app can actually render.
    ///
    /// Applied after loading, so hand-editing the file cannot produce a notch that
    /// exists but cannot be hovered. The expanded size is additionally held to at least
    /// the collapsed size, since the panel only ever grows.
    pub fn clamped(mut self) -> Self {
        self.collapsed_width = self.collapsed_width.clamp(MIN_COLLAPSED.0, MAX_COLLAPSED.0);
        self.collapsed_height = self.collapsed_height.clamp(MIN_COLLAPSED.1, MAX_COLLAPSED.1);
        self.expanded_width = self.expanded_width.clamp(MIN_EXPANDED.0, MAX_EXPANDED.0);
        self.expanded_height = self.expanded_height.clamp(MIN_EXPANDED.1, MAX_EXPANDED.1);

        self.expanded_width = self.expanded_width.max(self.collapsed_width);
        self.expanded_height = self.expanded_height.max(self.collapsed_height);

        self.hover_slack = self.hover_slack.clamp(0.0, 200.0);
        self.leave_slack = self.leave_slack.clamp(0.0, 400.0);

        // NaN survives clamp, and a NaN width propagates into the window region as a
        // garbage rectangle that Windows silently refuses.
        let d = Self::default();
        if !self.collapsed_width.is_finite() {
            self.collapsed_width = d.collapsed_width;
        }
        if !self.collapsed_height.is_finite() {
            self.collapsed_height = d.collapsed_height;
        }
        if !self.expanded_width.is_finite() {
            self.expanded_width = d.expanded_width;
        }
        if !self.expanded_height.is_finite() {
            self.expanded_height = d.expanded_height;
        }
        if !self.hover_slack.is_finite() {
            self.hover_slack = d.hover_slack;
        }
        if !self.leave_slack.is_finite() {
            self.leave_slack = d.leave_slack;
        }

        self
    }

    pub fn timer_mode(&self) -> crate::timer::Mode {
        if self.stopwatch {
            crate::timer::Mode::Stopwatch
        } else {
            crate::timer::Mode::Pomodoro
        }
    }

    /// Pomodoro phase lengths, converted from the minutes the file stores.
    pub fn durations(&self) -> crate::timer::Durations {
        crate::timer::Durations {
            work: f64::from(self.work_minutes) * 60.0,
            short_break: f64::from(self.break_minutes) * 60.0,
            long_break: f64::from(self.long_break_minutes) * 60.0,
            cycles: self.cycles_per_long_break,
        }
    }

    /// The parsed hotkeys, in the order the bridge registers them.
    pub fn hotkeys(&self) -> [Option<crate::hotkey::Hotkey>; 3] {
        [
            crate::hotkey::parse(&self.hotkey),
            crate::hotkey::parse(&self.capture_hotkey),
            crate::hotkey::parse(&self.launcher_hotkey),
        ]
    }

    pub fn collapsed(&self) -> (f32, f32) {
        (self.collapsed_width, self.collapsed_height)
    }

    pub fn expanded(&self) -> (f32, f32) {
        (self.expanded_width, self.expanded_height)
    }

    /// Parses config text, falling back to defaults on anything unparseable.
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str::<Self>(text).unwrap_or_default().clamped()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// Reads the config from disk. Any failure yields defaults, and a missing file
    /// additionally writes one out so there is something to edit.
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_json(&text),
            Err(_) => {
                let config = Self::default();
                let _ = config.save();
                config
            }
        }
    }

    /// Writes the config out, creating the directory if needed.
    ///
    /// Writes to a temporary file and renames over the target, so an interrupted save
    /// leaves the previous config intact rather than a half-written one the next start
    /// would reject.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = config_path() else {
            return Err(std::io::Error::other("no config directory"));
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json())?;
        std::fs::rename(&tmp, &path)
    }
}

/// The directory the config lives in: `%APPDATA%\Notchify` on Windows, and
/// `$XDG_CONFIG_HOME/notchify` or `~/.config/notchify` elsewhere so the tests have
/// somewhere to go.
pub fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|base| PathBuf::from(base).join("Notchify"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|base| base.join("notchify"))
    }
}

pub fn config_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.json"))
}

/// Splits the stored tint into the byte order a colour picker wants.
///
/// The tint is stored as 0xAARRGGBB, which is how it reads in a config file and how
/// Windows documents colour elsewhere, but the acrylic call wants ABGR and egui wants
/// separate channels. Both conversions live here because getting the order wrong is
/// invisible until a blue tint comes out orange.
pub fn tint_to_rgba(tint: u32) -> [u8; 4] {
    [
        ((tint >> 16) & 0xFF) as u8,
        ((tint >> 8) & 0xFF) as u8,
        (tint & 0xFF) as u8,
        ((tint >> 24) & 0xFF) as u8,
    ]
}

/// The inverse of [`tint_to_rgba`].
pub fn tint_from_rgba(rgba: [u8; 4]) -> u32 {
    (u32::from(rgba[3]) << 24)
        | (u32::from(rgba[0]) << 16)
        | (u32::from(rgba[1]) << 8)
        | u32::from(rgba[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_durations_are_a_standard_pomodoro() {
        let d = Config::default().durations();
        assert_eq!(d.work, 25.0 * 60.0);
        assert_eq!(d.short_break, 5.0 * 60.0);
        assert_eq!(d.long_break, 15.0 * 60.0);
        assert_eq!(d.cycles, 4);
    }

    #[test]
    fn the_default_hotkeys_parse() {
        let keys = Config::default().hotkeys();
        assert!(keys[0].is_some(), "hold the panel open");
        assert!(keys[1].is_some(), "capture text");
        assert_ne!(keys[0], keys[1], "two actions cannot share one combination");
    }

    #[test]
    fn a_bad_hotkey_degrades_to_none_rather_than_failing_to_load() {
        let mut c = Config::default();
        c.hotkey = "Ctrl+NotAKey".into();
        assert_eq!(c.hotkeys()[0], None);
        c.hotkey = String::new();
        assert_eq!(c.hotkeys()[0], None);
        // The other slot is unaffected by a bad entry in the first.
        assert!(c.hotkeys()[1].is_some());
    }

    #[test]
    fn the_tint_round_trips_through_rgba() {
        // The default: a dark, mostly transparent charcoal.
        let tint = 0x6618_181C;
        assert_eq!(tint_to_rgba(tint), [0x18, 0x18, 0x1C, 0x66]);
        assert_eq!(tint_from_rgba(tint_to_rgba(tint)), tint);
    }

    #[test]
    fn the_tint_channels_are_not_transposed() {
        // A pure, opaque red, which is the one value that catches every swapped pair:
        // red and blue reversed gives blue, and alpha in the wrong byte gives nothing.
        assert_eq!(tint_to_rgba(0xFFFF_0000), [0xFF, 0x00, 0x00, 0xFF]);
        assert_eq!(tint_from_rgba([0x00, 0x00, 0xFF, 0xFF]), 0xFF00_00FF);
    }

    #[test]
    fn a_fully_transparent_tint_survives() {
        assert_eq!(tint_from_rgba(tint_to_rgba(0x0000_0000)), 0);
        assert_eq!(tint_to_rgba(0)[3], 0);
    }

    #[test]
    fn defaults_round_trip() {
        let a = Config::default();
        let b = Config::from_json(&a.to_json());
        assert_eq!(a, b);
    }

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        // serde(default) on the struct is what makes adding a field later a non-event
        // for anyone with an existing config.
        let c = Config::from_json(r#"{"clock_24h": false}"#);
        assert!(!c.clock_24h);
        assert_eq!(c.expanded_width, Config::default().expanded_width);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        // A config written by a newer version must not break an older binary.
        let c = Config::from_json(r#"{"clock_24h": false, "future_option": 42}"#);
        assert!(!c.clock_24h);
    }

    #[test]
    fn malformed_json_yields_defaults() {
        assert_eq!(Config::from_json("{{{ not json"), Config::default());
        assert_eq!(Config::from_json(""), Config::default());
    }

    #[test]
    fn a_wrongly_typed_field_yields_defaults() {
        // serde fails the whole document, which is the safe outcome: a working notch
        // with default settings rather than none at all.
        assert_eq!(Config::from_json(r#"{"clock_24h": "yes"}"#), Config::default());
    }

    #[test]
    fn absurd_geometry_is_clamped_into_range() {
        let c = Config::from_json(
            r#"{"collapsed_width": 99999, "collapsed_height": 0, "expanded_width": 1}"#,
        );
        assert!(c.collapsed_width <= MAX_COLLAPSED.0, "{}", c.collapsed_width);
        assert!(c.collapsed_height >= MIN_COLLAPSED.1, "{}", c.collapsed_height);
        assert!(c.expanded_width >= MIN_EXPANDED.0, "{}", c.expanded_width);
    }

    #[test]
    fn expanded_is_never_smaller_than_collapsed() {
        // The panel only grows, so the reverse would animate it backwards.
        let c = Config::from_json(r#"{"collapsed_width": 600, "expanded_width": 300}"#);
        assert!(
            c.expanded_width >= c.collapsed_width,
            "collapsed {} expanded {}",
            c.collapsed_width,
            c.expanded_width
        );
    }

    #[test]
    fn nan_geometry_falls_back_to_defaults() {
        // JSON has no NaN literal, so this arrives through arithmetic rather than the
        // file — but clamp passes NaN straight through, and a NaN width reaches
        // SetWindowRgn as a garbage rectangle.
        let c = Config { collapsed_width: f32::NAN, ..Default::default() }.clamped();
        assert_eq!(c.collapsed_width, Config::default().collapsed_width);
    }

    #[test]
    fn infinite_geometry_is_clamped() {
        let c = Config { expanded_height: f32::INFINITY, ..Default::default() }.clamped();
        assert!(c.expanded_height.is_finite());
        assert!(c.expanded_height <= MAX_EXPANDED.1);
    }

    #[test]
    fn the_config_path_sits_under_a_named_folder() {
        // Guards against writing config.json loose in %APPDATA% or $HOME.
        if let Some(p) = config_path() {
            assert_eq!(p.file_name().unwrap(), "config.json");
            let parent = p.parent().unwrap().file_name().unwrap().to_string_lossy().to_string();
            assert!(parent.eq_ignore_ascii_case("notchify"), "parent was {parent}");
        }
    }

    #[test]
    fn the_tint_survives_a_round_trip() {
        let c = Config { acrylic_tint: 0xAABB_CCDD, ..Default::default() };
        assert_eq!(Config::from_json(&c.to_json()).acrylic_tint, 0xAABB_CCDD);
    }
}
