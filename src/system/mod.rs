//! Battery, network, volume, processor and memory load, and the privacy indicator.
//!
//! The interpretation of what Windows reports lives here and is portable, because that
//! is where the awkwardness is: `GetSystemPowerStatus` uses 255 for "don't know" on two
//! separate fields, and a volume nudge has to stay inside 0..1 however many times the
//! wheel is turned. The API calls themselves live in `system::win`.

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use win::SystemBridge;

#[cfg(not(windows))]
mod stub;

#[cfg(not(windows))]
pub use stub::SystemBridge;

/// How much one wheel notch moves the volume.
pub const VOLUME_STEP: f32 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Battery {
    /// None when Windows reports an unknown charge, which it does on some desktops and
    /// briefly after resume.
    pub percent: Option<u8>,
    pub charging: bool,
    /// False on a desktop with no battery at all, where the readout should be hidden
    /// rather than shown as empty.
    pub present: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetworkKind {
    #[default]
    None,
    Ethernet,
    WiFi,
    Cellular,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Network {
    pub kind: NetworkKind,
    /// SSID on Wi-Fi, adapter or profile name otherwise. Empty when unknown.
    pub name: String,
    /// 0–5 where the adapter reports it; Ethernet reports none.
    pub bars: Option<u8>,
    /// Whether the profile actually has internet, not merely a link. A Wi-Fi network
    /// behind an unaccepted captive portal is connected and not online.
    pub online: bool,
}

/// Whether the microphone or camera is in use right now.
///
/// Windows records this per application under the CapabilityAccessManager consent
/// store: a device in use has a start timestamp and no stop timestamp yet. It is the
/// same data the shell's own recording indicator reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Privacy {
    pub microphone: bool,
    pub camera: bool,
}

impl Privacy {
    /// Whether either device is live, which is what the collapsed pill asks.
    pub fn any(&self) -> bool {
        self.microphone || self.camera
    }
}

/// A session is live when it has started and not yet stopped.
///
/// Both values are FILETIME ticks. Windows writes the stop time back to zero while a
/// device is open, so a non-zero start with a zero stop is the "in use right now"
/// signal. A key that has never been used has both at zero.
pub fn session_live(last_start: u64, last_stop: u64) -> bool {
    last_start != 0 && last_stop == 0
}

/// Processor and memory load, each 0.0–1.0.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Load {
    pub cpu: f32,
    pub memory: f32,
}

/// Busy fraction between two `GetSystemTimes` samples.
///
/// Windows reports cumulative totals, so a single sample says nothing; the busy share
/// is whatever part of the elapsed total was not idle. Returns None when the counters
/// did not advance, which happens on the first sample and if the clock is stepped back.
pub fn cpu_busy(idle_delta: u64, total_delta: u64) -> Option<f32> {
    if total_delta == 0 || idle_delta > total_delta {
        return None;
    }
    Some(1.0 - (idle_delta as f32 / total_delta as f32))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    /// 0.0–1.0.
    pub level: f32,
    pub muted: bool,
}

impl Default for Volume {
    fn default() -> Self {
        Self { level: 0.0, muted: false }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemState {
    pub battery: Battery,
    pub network: Network,
    pub volume: Volume,
    pub privacy: Privacy,
    pub load: Load,
}

/// What the UI can ask the system worker to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SystemCommand {
    /// Move the master volume by this many wheel notches, positive for louder.
    NudgeVolume(i32),
    ToggleMute,
}

/// Windows uses 255 for "unknown" on both the percentage and the flag byte, and bit 7 of
/// the flag means no battery is fitted. Reading either as a number gives a laptop that
/// claims 255 % charge.
pub fn battery_from_raw(ac_line_status: u8, battery_flag: u8, life_percent: u8) -> Battery {
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;

    let present = battery_flag != UNKNOWN && battery_flag & NO_BATTERY == 0;
    let percent = match life_percent {
        UNKNOWN => None,
        p if p <= 100 => Some(p),
        // Anything else is out of spec; treat it as unknown rather than clamping to a
        // figure the system never claimed.
        _ => None,
    };

    Battery { percent, charging: ac_line_status == 1 && present, present }
}

/// Applies `steps` wheel notches to a volume level.
///
/// Clamped at both ends so holding the wheel at zero does not bank negative volume that
/// has to be scrolled back through before anything is audible.
pub fn step_volume(level: f32, steps: i32) -> f32 {
    let base = if level.is_finite() { level } else { 0.0 };
    (base + steps as f32 * VOLUME_STEP).clamp(0.0, 1.0)
}

/// Turns a stream of scroll deltas into whole wheel notches.
///
/// egui reports scrolling in pixels, and a single notch of a real wheel arrives as one
/// largish delta while a precision touchpad sends a drizzle of small ones. Accumulating
/// and keeping the remainder gives both the same feel without a touchpad swiping the
/// volume from silent to full.
#[derive(Debug, Clone, Copy)]
pub struct ScrollSteps {
    carry: f32,
    per_step: f32,
}

/// Pixels of scroll that make one notch. Roughly one detent of a standard wheel.
pub const PIXELS_PER_STEP: f32 = 24.0;

impl Default for ScrollSteps {
    fn default() -> Self {
        Self { carry: 0.0, per_step: PIXELS_PER_STEP }
    }
}

impl ScrollSteps {
    /// An accumulator with a different threshold, for an axis that should be harder to
    /// trigger than the volume.
    pub fn with_pixels_per_step(per_step: f32) -> Self {
        Self { carry: 0.0, per_step: per_step.max(1.0) }
    }

    /// Feeds one frame's scroll delta and returns the whole notches it completed.
    pub fn feed(&mut self, delta_px: f32) -> i32 {
        if !delta_px.is_finite() {
            return 0;
        }
        // A reversal should take effect at once rather than first spending the carry
        // banked in the other direction.
        if self.carry != 0.0 && self.carry.signum() != delta_px.signum() && delta_px != 0.0 {
            self.carry = 0.0;
        }
        self.carry += delta_px;

        let steps = (self.carry / self.per_step).trunc();
        self.carry -= steps * self.per_step;
        steps as i32
    }
}

impl Network {
    /// A short label for the collapsed pill, where there is room for very little.
    pub fn short_label(&self) -> String {
        match self.kind {
            NetworkKind::None => "Offline".into(),
            NetworkKind::Ethernet => "Ethernet".into(),
            NetworkKind::Cellular => {
                if self.name.is_empty() {
                    "Cellular".into()
                } else {
                    self.name.clone()
                }
            }
            NetworkKind::WiFi => {
                if self.name.is_empty() {
                    "Wi-Fi".into()
                } else {
                    self.name.clone()
                }
            }
        }
    }
}

impl Battery {
    /// Formatted for display, or None when there is nothing worth showing.
    pub fn label(&self) -> Option<String> {
        let percent = self.percent?;
        if !self.present {
            return None;
        }
        Some(if self.charging { format!("{percent}% ⚡") } else { format!("{percent}%") })
    }

    /// Whether to draw the readout in a warning colour.
    pub fn is_low(&self) -> bool {
        matches!(self.percent, Some(p) if p <= 20) && !self.charging
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_normal_laptop_battery_reads_through() {
        let b = battery_from_raw(0, 1, 73);
        assert_eq!(b.percent, Some(73));
        assert!(b.present);
        assert!(!b.charging);
    }

    #[test]
    fn plugged_in_reads_as_charging() {
        assert!(battery_from_raw(1, 1, 73).charging);
    }

    #[test]
    fn a_desktop_with_no_battery_is_marked_absent() {
        // Flag bit 7 set. Without this the panel shows an empty battery on a desktop.
        let b = battery_from_raw(1, 128, 255);
        assert!(!b.present);
        assert_eq!(b.percent, None);
        assert!(!b.charging, "a machine with no battery cannot be charging");
    }

    #[test]
    fn an_unknown_percentage_is_not_a_number() {
        // 255 is Windows' "unknown", and reading it as a figure gives 255 % charge.
        assert_eq!(battery_from_raw(0, 1, 255).percent, None);
        assert_eq!(battery_from_raw(0, 255, 50).percent, Some(50));
        assert!(!battery_from_raw(0, 255, 50).present);
    }

    #[test]
    fn an_out_of_spec_percentage_is_discarded() {
        assert_eq!(battery_from_raw(0, 1, 120).percent, None);
    }

    #[test]
    fn the_label_hides_what_cannot_be_shown() {
        assert_eq!(battery_from_raw(0, 128, 255).label(), None);
        assert_eq!(battery_from_raw(0, 1, 255).label(), None);
        assert_eq!(battery_from_raw(0, 1, 42).label().as_deref(), Some("42%"));
        assert!(battery_from_raw(1, 1, 42).label().unwrap().contains('⚡'));
    }

    #[test]
    fn low_battery_only_counts_on_battery_power() {
        assert!(battery_from_raw(0, 1, 15).is_low());
        assert!(!battery_from_raw(1, 1, 15).is_low(), "charging is not low");
        assert!(!battery_from_raw(0, 1, 50).is_low());
        assert!(!battery_from_raw(0, 1, 255).is_low(), "unknown is not low");
    }

    #[test]
    fn volume_steps_in_both_directions() {
        assert!((step_volume(0.50, 1) - 0.52).abs() < 1e-5);
        assert!((step_volume(0.50, -1) - 0.48).abs() < 1e-5);
        assert!((step_volume(0.50, 5) - 0.60).abs() < 1e-5);
    }

    #[test]
    fn volume_clamps_without_banking_overshoot() {
        // Scrolling hard at the bottom must not store negative volume that then has to
        // be scrolled back through before anything is heard.
        assert_eq!(step_volume(0.0, -50), 0.0);
        assert_eq!(step_volume(1.0, 50), 1.0);
        assert_eq!(step_volume(0.01, -1), 0.0);
    }

    #[test]
    fn volume_survives_a_non_finite_level() {
        assert_eq!(step_volume(f32::NAN, 1), VOLUME_STEP);
        assert!(step_volume(f32::INFINITY, -1) <= 1.0);
    }

    #[test]
    fn small_scrolls_accumulate_into_one_notch() {
        let mut acc = ScrollSteps::default();
        // A touchpad drizzle: nothing until enough has arrived, then exactly one notch.
        assert_eq!(acc.feed(8.0), 0);
        assert_eq!(acc.feed(8.0), 0);
        assert_eq!(acc.feed(9.0), 1);
    }

    #[test]
    fn one_large_scroll_yields_several_notches() {
        let mut acc = ScrollSteps::default();
        assert_eq!(acc.feed(72.0), 3);
        // The remainder carries rather than being thrown away.
        assert_eq!(acc.feed(12.0), 0);
        assert_eq!(acc.feed(12.0), 1);
    }

    #[test]
    fn reversing_direction_does_not_spend_the_old_carry_first() {
        let mut acc = ScrollSteps::default();
        assert_eq!(acc.feed(20.0), 0);
        // Without the reset this would need 44 px of downward scroll to register one
        // notch down, which feels like the wheel is stuck.
        assert_eq!(acc.feed(-24.0), -1);
    }

    #[test]
    fn scrolling_down_counts_down() {
        let mut acc = ScrollSteps::default();
        assert_eq!(acc.feed(-48.0), -2);
    }

    #[test]
    fn a_raised_threshold_takes_more_scrolling() {
        let mut acc = ScrollSteps::with_pixels_per_step(90.0);
        assert_eq!(acc.feed(80.0), 0, "a diagonal nudge must not count");
        assert_eq!(acc.feed(20.0), 1);

        // A threshold below one pixel would fire on every frame of a smooth scroll.
        let mut floored = ScrollSteps::with_pixels_per_step(0.0);
        assert_eq!(floored.feed(1.0), 1);
    }

    #[test]
    fn a_non_finite_delta_is_ignored() {
        let mut acc = ScrollSteps::default();
        assert_eq!(acc.feed(f32::NAN), 0);
        assert_eq!(acc.feed(24.0), 1, "the accumulator still works afterwards");
    }

    #[test]
    fn the_network_label_falls_back_when_unnamed() {
        let wifi = Network { kind: NetworkKind::WiFi, ..Default::default() };
        assert_eq!(wifi.short_label(), "Wi-Fi");

        let named = Network { kind: NetworkKind::WiFi, name: "Home".into(), ..Default::default() };
        assert_eq!(named.short_label(), "Home");

        // Ethernet has no SSID to show, so the name is never used for it.
        let eth = Network { kind: NetworkKind::Ethernet, name: "x".into(), ..Default::default() };
        assert_eq!(eth.short_label(), "Ethernet");

        assert_eq!(Network::default().short_label(), "Offline");
    }
}

#[cfg(test)]
mod privacy_tests {
    use super::*;

    #[test]
    fn a_device_in_use_has_started_and_not_stopped() {
        assert!(session_live(133_000_000_000_000_000, 0));
    }

    #[test]
    fn a_finished_session_is_not_live() {
        assert!(!session_live(133_000_000_000_000_000, 133_000_000_000_000_900));
    }

    #[test]
    fn a_device_never_used_is_not_live() {
        assert!(!session_live(0, 0));
        // A stop with no start is nonsense, and must not read as in use.
        assert!(!session_live(0, 133_000_000_000_000_900));
    }

    #[test]
    fn privacy_reports_either_device() {
        assert!(!Privacy::default().any());
        assert!(Privacy { microphone: true, camera: false }.any());
        assert!(Privacy { microphone: false, camera: true }.any());
    }

    #[test]
    fn cpu_load_is_the_share_that_was_not_idle() {
        assert_eq!(cpu_busy(0, 1000), Some(1.0));
        assert_eq!(cpu_busy(1000, 1000), Some(0.0));
        assert_eq!(cpu_busy(750, 1000), Some(0.25));
    }

    #[test]
    fn cpu_load_needs_two_usable_samples() {
        // The first sample has no previous total to subtract from.
        assert_eq!(cpu_busy(0, 0), None);
        // Idle cannot exceed the total; if it does the counters were reset.
        assert_eq!(cpu_busy(2000, 1000), None);
    }
}
