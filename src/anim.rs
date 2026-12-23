//! A critically-damped spring, ported from the lyrics animation in x22.
//!
//! egui animates imperatively and linearly, which looks mechanical for a notch that
//! expands or a dock icon that swells under the cursor. A spring gives motion that
//! settles instead of stopping, and it can be retargeted mid-flight without a visible
//! discontinuity — which matters because the cursor moves while the animation runs.

/// Integration substep. Small and fixed so the motion does not change character when
/// the frame rate does; a spring integrated with a variable `dt` visibly stiffens on a
/// slow frame and can diverge outright on a very slow one.
const SUBSTEP_MS: f32 = 4.0;

/// Longest frame we integrate. Past this the app was most likely paused or the machine
/// slept, and replaying the whole gap would fling every spring across the screen.
const MAX_FRAME_MS: f32 = 64.0;

#[derive(Debug, Clone)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    tension: f32,
    friction: f32,
}

impl Default for Spring {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl Spring {
    /// Defaults are the ones x22 settled on: taut enough to feel responsive, damped
    /// just short of oscillating.
    pub fn new(start: f32) -> Self {
        Self { value: start, target: start, velocity: 0.0, tension: 170.0, friction: 26.0 }
    }

    pub fn with_constants(start: f32, tension: f32, friction: f32) -> Self {
        Self { value: start, target: start, velocity: 0.0, tension, friction }
    }

    /// Jump straight there, no motion. For first paint and for track changes, where
    /// animating from the old value would read as a glitch rather than a transition.
    // Nothing calls this yet. It was written for track changes, where animating from the
    // previous track's values reads as a glitch, but the media view was built to
    // cross-fade instead and never needed it.
    #[allow(dead_code)]
    pub fn snap(&mut self, to: f32) {
        self.value = to;
        self.target = to;
        self.velocity = 0.0;
    }

    pub fn set_target(&mut self, to: f32) {
        self.target = to;
    }

    /// True once the spring has effectively arrived, so callers can stop asking for
    /// repaints and let the app go idle. Without this an egui overlay repaints forever
    /// and the idle CPU cost never drops.
    pub fn at_rest(&self) -> bool {
        (self.value - self.target).abs() < 0.01 && self.velocity.abs() < 0.01
    }

    pub fn step(&mut self, dt_ms: f32) {
        if self.at_rest() {
            // Snap the remainder away, otherwise `value` creeps toward `target` forever
            // and `at_rest` keeps requesting one more frame.
            self.value = self.target;
            self.velocity = 0.0;
            return;
        }

        let mut remaining = dt_ms.clamp(0.0, MAX_FRAME_MS);
        while remaining > 0.0 {
            let h = remaining.min(SUBSTEP_MS) / 1000.0;
            let accel = -self.tension * (self.value - self.target) - self.friction * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            remaining -= SUBSTEP_MS;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(s: &mut Spring) {
        for _ in 0..600 {
            s.step(16.0);
        }
    }

    #[test]
    fn reaches_its_target() {
        let mut s = Spring::new(0.0);
        s.set_target(100.0);
        settle(&mut s);
        assert!((s.value - 100.0).abs() < 0.1, "settled at {}", s.value);
        assert!(s.at_rest());
    }

    #[test]
    fn barely_overshoots() {
        // Critically damped means it should arrive without a visible bounce. A little
        // overshoot is fine; a spring that sails 20% past its target is not.
        let mut s = Spring::new(0.0);
        s.set_target(100.0);
        let mut peak = 0.0f32;
        for _ in 0..600 {
            s.step(16.0);
            peak = peak.max(s.value);
        }
        assert!(peak < 108.0, "overshot to {peak}");
    }

    #[test]
    fn snap_leaves_no_motion() {
        let mut s = Spring::new(0.0);
        s.set_target(500.0);
        s.step(16.0);
        s.snap(42.0);
        assert_eq!(s.value, 42.0);
        assert!(s.at_rest());
        s.step(16.0);
        assert_eq!(s.value, 42.0, "a snapped spring must not drift");
    }

    #[test]
    fn a_long_pause_does_not_fling_it() {
        // Simulates the machine sleeping mid-animation. Integrating the true gap would
        // accelerate the spring far past its target.
        let mut s = Spring::new(0.0);
        s.set_target(100.0);
        s.step(60_000.0);
        assert!(s.value <= 100.5, "flung to {} after a long pause", s.value);
    }

    #[test]
    fn retargeting_midflight_is_continuous() {
        let mut s = Spring::new(0.0);
        s.set_target(100.0);
        for _ in 0..5 {
            s.step(16.0);
        }
        let before = s.value;
        s.set_target(-50.0);
        s.step(16.0);
        // It should turn around smoothly, not teleport.
        assert!((s.value - before).abs() < 20.0, "jumped from {before} to {}", s.value);
    }
}
