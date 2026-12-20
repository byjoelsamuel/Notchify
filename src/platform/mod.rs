//! Thin platform layer. Everything Win32 lives behind these functions so the rest of
//! the app talks in rectangles and booleans, and so the crate still compiles on Linux
//! for the sake of running the portable test suites in CI.

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod stub;

#[cfg(not(windows))]
pub use stub::*;

/// A screen rectangle in physical pixels. Win32 works in physical pixels throughout,
/// egui in logical points, and conflating the two is the easiest way to get a notch
/// that is the wrong size on a scaled display — so the boundary is explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PxRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PxRect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// Half-open on the right and bottom edges, which is how Win32 treats monitor
    /// rectangles: the pixel at `x + w` belongs to the next monitor along.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// Whether two rectangles differ by more than a pixel on any edge.
    ///
    /// Used to decide whether the overlay window actually needs moving. Comparing for
    /// exact equality would fire a `SetWindowPos` on every frame whenever a DPI
    /// conversion rounds one way on the window and the other on the computed rectangle.
    pub fn differs_from(&self, other: PxRect) -> bool {
        (self.x - other.x).abs() > 1
            || (self.y - other.y).abs() > 1
            || (self.w - other.w).abs() > 1
            || (self.h - other.h).abs() > 1
    }
}

/// The monitor holding a point, if any of them do.
///
/// A cursor can briefly sit outside every monitor rectangle on a staggered multi-monitor
/// desktop, so this returns None rather than guessing and letting the notch jump.
pub fn monitor_containing(monitors: &[PxRect], x: i32, y: i32) -> Option<PxRect> {
    monitors.iter().copied().find(|m| m.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A 1080p primary with a 1440p monitor to its left, which is the arrangement that
    // produces negative coordinates and catches sign mistakes.
    const LEFT: PxRect = PxRect { x: -2560, y: 0, w: 2560, h: 1440 };
    const PRIMARY: PxRect = PxRect { x: 0, y: 0, w: 1920, h: 1080 };

    #[test]
    fn a_point_lands_on_the_monitor_holding_it() {
        let monitors = [PRIMARY, LEFT];
        assert_eq!(monitor_containing(&monitors, 100, 100), Some(PRIMARY));
        assert_eq!(monitor_containing(&monitors, -100, 100), Some(LEFT));
    }

    #[test]
    fn the_shared_edge_belongs_to_exactly_one_monitor() {
        let monitors = [PRIMARY, LEFT];
        // x = 0 is the primary's first column, not the left monitor's last.
        assert_eq!(monitor_containing(&monitors, 0, 0), Some(PRIMARY));
        assert_eq!(monitor_containing(&monitors, -1, 0), Some(LEFT));
    }

    #[test]
    fn a_point_on_no_monitor_is_none() {
        // Below the primary but beside nothing, which a staggered desktop allows.
        assert_eq!(monitor_containing(&[PRIMARY], 100, 2000), None);
        assert_eq!(monitor_containing(&[], 0, 0), None);
    }

    #[test]
    fn a_rectangle_that_moved_by_a_pixel_is_not_worth_moving() {
        let r = PxRect::new(100, 0, 520, 184);
        assert!(!r.differs_from(PxRect::new(101, 1, 519, 185)));
        assert!(r.differs_from(PxRect::new(103, 0, 520, 184)));
        assert!(r.differs_from(PxRect::new(100, 0, 520, 190)));
    }
}
