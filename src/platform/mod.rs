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
}
