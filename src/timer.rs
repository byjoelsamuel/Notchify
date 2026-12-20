//! Pomodoro and stopwatch.
//!
//! No Windows API at all, which makes this the one feature that is testable end to end.
//! It is advanced by the same frame delta that drives the springs rather than by
//! counting ticks, so a dropped frame costs no time — and because the overlay
//! deliberately idles at two frames a second, a delta of several minutes is ordinary
//! rather than exceptional. Crossing more than one phase boundary in a single advance
//! is therefore a normal path, not an edge case.

/// The shortest a phase may be. Zero-length phases would make `advance` loop forever
/// chasing a boundary it is always already past.
const MIN_PHASE_SECS: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Work,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Work => "Focus",
            Phase::ShortBreak => "Break",
            Phase::LongBreak => "Long break",
        }
    }

    pub fn is_break(self) -> bool {
        !matches!(self, Phase::Work)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Pomodoro,
    /// Counts up with no phases and no end.
    Stopwatch,
}

/// Phase lengths, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Durations {
    pub work: f64,
    pub short_break: f64,
    pub long_break: f64,
    /// Work phases between long breaks.
    pub cycles: u32,
}

impl Default for Durations {
    fn default() -> Self {
        Self { work: 25.0 * 60.0, short_break: 5.0 * 60.0, long_break: 15.0 * 60.0, cycles: 4 }
    }
}

impl Durations {
    /// The length of a phase, floored so no phase can be instantaneous.
    fn of(&self, phase: Phase) -> f64 {
        let raw = match phase {
            Phase::Work => self.work,
            Phase::ShortBreak => self.short_break,
            Phase::LongBreak => self.long_break,
        };
        if raw.is_finite() {
            raw.max(MIN_PHASE_SECS)
        } else {
            MIN_PHASE_SECS
        }
    }

    /// Work phases per long break, floored at one for the same reason.
    fn cycles(&self) -> u32 {
        self.cycles.max(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Timer {
    pub mode: Mode,
    pub phase: Phase,
    pub running: bool,
    /// Seconds into the current phase, or since the stopwatch started.
    elapsed: f64,
    /// Work phases finished since the last reset.
    pub completed: u32,
}

impl Timer {
    pub fn new(mode: Mode) -> Self {
        Self { mode, ..Self::default() }
    }

    /// Advances by a frame delta, returning the phase it finished in if one ended.
    ///
    /// Returns the phase that *completed*, which is what a notification would announce;
    /// the timer's own `phase` is by then the next one. Only the last completed phase is
    /// reported when a single advance crosses several, since the point of the return is
    /// to say "something just finished", not to replay history.
    pub fn advance(&mut self, dt_secs: f64, durations: &Durations) -> Option<Phase> {
        if !self.running || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return None;
        }
        self.elapsed += dt_secs;

        if self.mode == Mode::Stopwatch {
            return None;
        }

        let mut finished = None;
        // A long idle can carry the timer through several phases at once. Each phase is
        // at least a second long, so this terminates.
        while self.elapsed >= durations.of(self.phase) {
            self.elapsed -= durations.of(self.phase);
            finished = Some(self.phase);
            self.phase = self.next_phase(durations);
        }
        finished
    }

    fn next_phase(&mut self, durations: &Durations) -> Phase {
        match self.phase {
            Phase::Work => {
                self.completed += 1;
                if self.completed.is_multiple_of(durations.cycles()) {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            // A break always returns to work, long or short.
            Phase::ShortBreak | Phase::LongBreak => Phase::Work,
        }
    }

    /// Seconds left in the phase, or None in stopwatch mode, which has no end.
    pub fn remaining(&self, durations: &Durations) -> Option<f64> {
        match self.mode {
            Mode::Stopwatch => None,
            Mode::Pomodoro => Some((durations.of(self.phase) - self.elapsed).max(0.0)),
        }
    }

    /// Seconds on the clock: counting down in Pomodoro, up on the stopwatch.
    pub fn display_secs(&self, durations: &Durations) -> f64 {
        self.remaining(durations).unwrap_or(self.elapsed)
    }

    /// How far through the phase, 0 to 1. Always 0 on the stopwatch, which has nothing
    /// to be a fraction of.
    pub fn progress(&self, durations: &Durations) -> f32 {
        match self.mode {
            Mode::Stopwatch => 0.0,
            Mode::Pomodoro => (self.elapsed / durations.of(self.phase)).clamp(0.0, 1.0) as f32,
        }
    }

    pub fn toggle(&mut self) {
        self.running = !self.running;
    }

    /// Back to a fresh first work phase, stopped.
    pub fn reset(&mut self) {
        let mode = self.mode;
        *self = Self { mode, ..Self::default() };
    }

    /// Ends the current phase now and moves to the next.
    pub fn skip(&mut self, durations: &Durations) {
        if self.mode == Mode::Stopwatch {
            self.elapsed = 0.0;
            return;
        }
        self.elapsed = 0.0;
        self.phase = self.next_phase(durations);
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        *self = Self { mode, ..Self::default() };
    }

    /// Whether there is anything worth showing in the collapsed pill.
    pub fn is_active(&self) -> bool {
        self.running || self.elapsed > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quick() -> Durations {
        Durations { work: 10.0, short_break: 4.0, long_break: 20.0, cycles: 4 }
    }

    fn started() -> Timer {
        Timer { running: true, ..Timer::default() }
    }

    #[test]
    fn a_stopped_timer_does_not_move() {
        let mut t = Timer::default();
        assert_eq!(t.advance(5.0, &quick()), None);
        assert_eq!(t.remaining(&quick()), Some(10.0));
    }

    #[test]
    fn work_counts_down() {
        let mut t = started();
        assert_eq!(t.advance(3.0, &quick()), None);
        assert_eq!(t.remaining(&quick()), Some(7.0));
        assert!((t.progress(&quick()) - 0.3).abs() < 1e-5);
    }

    #[test]
    fn finishing_work_starts_a_short_break() {
        let mut t = started();
        assert_eq!(t.advance(10.0, &quick()), Some(Phase::Work));
        assert_eq!(t.phase, Phase::ShortBreak);
        assert_eq!(t.completed, 1);
        // The overshoot carries into the new phase rather than being discarded.
        assert_eq!(t.remaining(&quick()), Some(4.0));
    }

    #[test]
    fn the_overshoot_carries_into_the_next_phase() {
        let mut t = started();
        t.advance(13.0, &quick());
        assert_eq!(t.phase, Phase::ShortBreak);
        assert_eq!(t.remaining(&quick()), Some(1.0));
    }

    #[test]
    fn the_fourth_work_phase_earns_a_long_break() {
        let mut t = started();
        let d = quick();
        for _ in 0..3 {
            t.advance(10.0, &d);
            assert_eq!(t.phase, Phase::ShortBreak);
            t.advance(4.0, &d);
            assert_eq!(t.phase, Phase::Work);
        }
        t.advance(10.0, &d);
        assert_eq!(t.phase, Phase::LongBreak);
        assert_eq!(t.completed, 4);
        // And back to work after it.
        t.advance(20.0, &d);
        assert_eq!(t.phase, Phase::Work);
    }

    #[test]
    fn one_long_advance_crosses_several_phases() {
        // The overlay idles at two frames a second and can be left alone for an hour, so
        // this is the ordinary path rather than an edge case.
        let mut t = started();
        let d = quick();
        let finished = t.advance(14.0 * 4.0, &d);
        assert!(finished.is_some(), "something finished");
        assert_eq!(t.completed, 4);
        assert_eq!(t.phase, Phase::LongBreak);
    }

    #[test]
    fn a_zero_length_phase_cannot_hang() {
        // Floored to a second, so the boundary loop always makes progress. Without the
        // floor this spins forever.
        let d = Durations { work: 0.0, short_break: 0.0, long_break: 0.0, cycles: 0 };
        let mut t = started();
        t.advance(10.0, &d);
        assert!(t.completed > 0);
    }

    #[test]
    fn a_non_finite_duration_cannot_hang() {
        let d = Durations { work: f64::NAN, short_break: 1.0, long_break: 1.0, cycles: 1 };
        let mut t = started();
        t.advance(5.0, &d);
        assert!(t.completed > 0);
    }

    #[test]
    fn a_non_finite_delta_is_ignored() {
        let mut t = started();
        assert_eq!(t.advance(f64::NAN, &quick()), None);
        assert_eq!(t.advance(-1.0, &quick()), None);
        assert_eq!(t.remaining(&quick()), Some(10.0));
    }

    #[test]
    fn the_stopwatch_counts_up_and_never_changes_phase() {
        let mut t = Timer { mode: Mode::Stopwatch, running: true, ..Timer::default() };
        assert_eq!(t.advance(90.0, &quick()), None);
        assert_eq!(t.phase, Phase::Work);
        assert_eq!(t.remaining(&quick()), None);
        assert_eq!(t.display_secs(&quick()), 90.0);
        assert_eq!(t.progress(&quick()), 0.0);
    }

    #[test]
    fn skip_ends_the_phase_without_waiting() {
        let mut t = started();
        t.advance(2.0, &quick());
        t.skip(&quick());
        assert_eq!(t.phase, Phase::ShortBreak);
        assert_eq!(t.remaining(&quick()), Some(4.0));
        assert_eq!(t.completed, 1);
    }

    #[test]
    fn reset_clears_the_cycle_count_and_stops() {
        let mut t = started();
        t.advance(10.0, &quick());
        t.reset();
        assert_eq!(t.completed, 0);
        assert_eq!(t.phase, Phase::Work);
        assert!(!t.running);
    }

    #[test]
    fn changing_mode_starts_over() {
        let mut t = started();
        t.advance(5.0, &quick());
        t.set_mode(Mode::Stopwatch);
        assert_eq!(t.display_secs(&quick()), 0.0);
        assert!(!t.running);

        // Setting the mode it is already in leaves it alone.
        let mut u = Timer { mode: Mode::Stopwatch, running: true, ..Timer::default() };
        u.advance(5.0, &quick());
        u.set_mode(Mode::Stopwatch);
        assert_eq!(u.display_secs(&quick()), 5.0);
    }

    #[test]
    fn activity_is_what_the_pill_should_show() {
        let mut t = Timer::default();
        assert!(!t.is_active(), "an untouched timer is not worth pill space");
        t.running = true;
        assert!(t.is_active());
        t.advance(3.0, &quick());
        t.running = false;
        assert!(t.is_active(), "paused mid-phase is still worth showing");
    }

    #[test]
    fn progress_stays_inside_the_unit_range() {
        let mut t = started();
        t.elapsed = 1e9;
        assert_eq!(t.progress(&quick()), 1.0);
        t.elapsed = -1e9;
        assert_eq!(t.progress(&quick()), 0.0);
    }
}
