//! Geometry for the notch, and the one place physical pixels and logical points meet.
//!
//! egui lays out in logical points; Win32 regions are in physical pixels. Every
//! conversion happens here so the rest of the code can stay in one unit or the other.

use egui::Context;

use crate::config::Config;
use crate::platform::PxRect;

const CORNER_COLLAPSED: f32 = 14.0;
const CORNER_EXPANDED: f32 = 22.0;

/// A screen-space rectangle in physical pixels, with a `contains` that takes floats.
#[derive(Debug, Clone, Copy)]
pub struct HotZone {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl HotZone {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Geometry {
    /// Logical points per physical pixel, as egui reports it.
    pub scale: f32,
    /// The window's own rectangle on screen, in physical pixels.
    pub window: PxRect,
    /// Collapsed size in logical points.
    pub collapsed: (f32, f32),
    /// Expanded size in logical points. The window is created at this size and only the
    /// region changes, so nothing is ever resized mid-animation.
    pub expanded: (f32, f32),
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Geometry {
    /// Geometry for the overlay on a given monitor.
    ///
    /// The monitor is passed in rather than queried here so this stays portable, and so
    /// that the caller decides *when* the monitor may change: re-targeting mid-animation
    /// would throw the panel across the desktop while it was open.
    pub fn for_screen(ctx: &Context, screen: PxRect, config: &Config) -> Self {
        let scale = ctx.pixels_per_point();
        let expanded = config.expanded();

        // Centred horizontally against the physical top edge. Computed rather than
        // queried so it stays right if the window is nudged.
        let w = (expanded.0 * scale).round() as i32;
        let h_px = (expanded.1 * scale).round() as i32;
        let window = PxRect::new(screen.x + (screen.w - w) / 2, screen.y, w, h_px);

        Self { scale, window, collapsed: config.collapsed(), expanded }
    }

    /// Current panel size in logical points.
    pub fn panel_size(&self, openness: f32) -> (f32, f32) {
        (
            lerp(self.collapsed.0, self.expanded.0, openness),
            lerp(self.collapsed.1, self.expanded.1, openness),
        )
    }

    /// The panel's rectangle within the window, in logical points. The window is the
    /// full expanded size, so the panel is centred horizontally inside it and pinned to
    /// the top.
    pub fn panel_rect(&self, openness: f32) -> egui::Rect {
        let (w, h) = self.panel_size(openness);
        let x0 = (self.expanded.0 - w) * 0.5;
        egui::Rect::from_min_size(egui::Pos2::new(x0, 0.0), egui::Vec2::new(w, h))
    }

    /// The region to clip the window to, in physical pixels relative to the window.
    pub fn window_region(&self, openness: f32) -> PxRect {
        let (w, h) = self.panel_size(openness);
        let wp = (w * self.scale).round() as i32;
        let hp = (h * self.scale).round() as i32;
        let x = ((self.expanded.0 * self.scale).round() as i32 - wp) / 2;
        PxRect::new(x, 0, wp, hp)
    }

    /// Corner radius in logical points at the current openness.
    pub fn corner(&self, openness: f32) -> f32 {
        lerp(CORNER_COLLAPSED, CORNER_EXPANDED, openness)
    }

    /// Corner radius in physical pixels, for the region.
    pub fn corner_px(&self, openness: f32) -> i32 {
        (self.corner(openness) * self.scale).round() as i32
    }

    /// The screen rectangle, in physical pixels, within which the cursor counts as being
    /// on the notch. `slack` is in logical points and widens it on every side except the
    /// top, where there is no screen left to reach from.
    pub fn hot_zone(&self, openness: f32, slack: f32) -> HotZone {
        let region = self.window_region(openness);
        let s = slack * self.scale;
        HotZone {
            x0: (self.window.x + region.x) as f32 - s,
            y0: self.window.y as f32,
            x1: (self.window.x + region.x + region.w) as f32 + s,
            y1: (self.window.y + region.y + region.h) as f32 + s,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLLAPSED: (f32, f32) = (190.0, 32.0);
    const EXPANDED: (f32, f32) = (520.0, 184.0);

    fn geo(scale: f32) -> Geometry {
        Geometry {
            scale,
            window: PxRect::new(100, 0, (EXPANDED.0 * scale) as i32, (EXPANDED.1 * scale) as i32),
            collapsed: COLLAPSED,
            expanded: EXPANDED,
        }
    }

    #[test]
    fn the_region_is_centred_in_the_window() {
        let g = geo(1.0);
        let collapsed = g.window_region(0.0);
        assert_eq!(collapsed.w, COLLAPSED.0 as i32);
        let right_gap = EXPANDED.0 as i32 - (collapsed.x + collapsed.w);
        assert!((collapsed.x - right_gap).abs() <= 1, "left {} right {right_gap}", collapsed.x);
    }

    #[test]
    fn fully_open_fills_the_window() {
        let g = geo(1.0);
        let open = g.window_region(1.0);
        assert_eq!(open.x, 0);
        assert_eq!(open.w, EXPANDED.0 as i32);
        assert_eq!(open.h, EXPANDED.1 as i32);
    }

    #[test]
    fn scaling_multiplies_the_region() {
        // The 150% display case, which is where a points/pixels mix-up shows up as a
        // notch two thirds the size it should be.
        let g = geo(1.5);
        let open = g.window_region(1.0);
        assert_eq!(open.w, (EXPANDED.0 * 1.5).round() as i32);
        assert_eq!(open.h, (EXPANDED.1 * 1.5).round() as i32);
    }

    #[test]
    fn the_hot_zone_covers_the_collapsed_pill() {
        let g = geo(1.0);
        let z = g.hot_zone(0.0, 0.0);
        let r = g.window_region(0.0);
        assert!(z.contains((100 + r.x + 1) as f32, 1.0));
        assert!(z.contains((100 + r.x + r.w - 1) as f32, (r.h - 1) as f32));
        // Just below the pill is outside, before slack is applied.
        assert!(!z.contains((100 + r.x + 1) as f32, (r.h + 5) as f32));
    }

    #[test]
    fn slack_widens_the_hot_zone() {
        let g = geo(1.0);
        let tight = g.hot_zone(0.0, 0.0);
        let loose = g.hot_zone(0.0, 10.0);
        assert!(loose.x0 < tight.x0);
        assert!(loose.y1 > tight.y1);
        // Never above the top of the screen: there is nothing there to hover.
        assert_eq!(loose.y0, tight.y0);
    }
}
