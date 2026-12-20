//! Screen-region text capture.
//!
//! Drag a rectangle, capture those pixels, hand them to the OCR engine Windows already
//! ships, and put the text on the clipboard so it lands in the history alongside
//! everything else that was copied.
//!
//! The geometry is portable and tested. A drag can start at any corner and can wander
//! off the edge of the desktop, and a desktop with monitors above or to the left of the
//! primary has negative coordinates, so turning two cursor positions into a rectangle
//! that can be captured is more than a subtraction.

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use win::{capture, recognise};

#[cfg(windows)]
mod view;

#[cfg(windows)]
pub use view::Selection;

use crate::platform::PxRect;

/// The smallest region worth recognising, in physical pixels. Below this a drag is
/// almost certainly a stray click.
pub const MIN_REGION: i32 = 8;

/// Turns two drag corners into a rectangle with positive width and height.
///
/// The drag can start at any corner, so neither point is reliably the top left.
pub fn normalise(a: (i32, i32), b: (i32, i32)) -> PxRect {
    let x0 = a.0.min(b.0);
    let y0 = a.1.min(b.1);
    let x1 = a.0.max(b.0);
    let y1 = a.1.max(b.1);
    PxRect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Clips a region to the bounds it will be captured from, returning None if nothing
/// usable is left.
///
/// A drag that leaves the desktop is normal: the cursor stops at the edge but the last
/// reported position can sit outside a monitor on a staggered arrangement.
pub fn clip_to(region: PxRect, bounds: PxRect) -> Option<PxRect> {
    let x0 = region.x.max(bounds.x);
    let y0 = region.y.max(bounds.y);
    let x1 = (region.x + region.w).min(bounds.x + bounds.w);
    let y1 = (region.y + region.h).min(bounds.y + bounds.h);

    if x1 - x0 < MIN_REGION || y1 - y0 < MIN_REGION {
        return None;
    }
    Some(PxRect::new(x0, y0, x1 - x0, y1 - y0))
}

/// The factor a captured region must be scaled by to fit the OCR engine's limit, or None
/// when it already fits.
///
/// `OcrEngine` refuses an image past `MaxImageDimension` outright, so a selection across
/// a wide desktop has to be scaled rather than rejected.
pub fn ocr_scale(width: u32, height: u32, max_dimension: u32) -> Option<f32> {
    if max_dimension == 0 || width == 0 || height == 0 {
        return None;
    }
    let longest = width.max(height);
    if longest <= max_dimension {
        return None;
    }
    Some(max_dimension as f32 / longest as f32)
}

/// Collapses the engine's line breaks into something worth pasting.
///
/// `OcrResult::Text` joins lines with spaces already, but recognised text routinely
/// carries doubled spaces where the engine saw a wide gap, and leading or trailing
/// whitespace from the region's margins.
pub fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending = false;
    for c in text.trim().chars() {
        if c.is_whitespace() {
            pending = true;
            continue;
        }
        if pending && !out.is_empty() {
            out.push(' ');
        }
        pending = false;
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: PxRect = PxRect { x: 0, y: 0, w: 1920, h: 1080 };

    #[test]
    fn a_drag_from_any_corner_gives_the_same_rectangle() {
        let expected = PxRect::new(100, 200, 300, 400);
        assert_eq!(normalise((100, 200), (400, 600)), expected);
        assert_eq!(normalise((400, 600), (100, 200)), expected);
        assert_eq!(normalise((400, 200), (100, 600)), expected);
        assert_eq!(normalise((100, 600), (400, 200)), expected);
    }

    #[test]
    fn a_drag_across_negative_coordinates_still_works() {
        // A monitor to the left of the primary puts the drag at negative x.
        assert_eq!(normalise((-500, 100), (-200, 300)), PxRect::new(-500, 100, 300, 200));
    }

    #[test]
    fn a_region_inside_the_desktop_is_unchanged() {
        let r = PxRect::new(100, 100, 200, 200);
        assert_eq!(clip_to(r, DESKTOP), Some(r));
    }

    #[test]
    fn a_region_running_off_the_edge_is_clipped() {
        let clipped = clip_to(PxRect::new(1800, 1000, 400, 400), DESKTOP).unwrap();
        assert_eq!(clipped, PxRect::new(1800, 1000, 120, 80));
    }

    #[test]
    fn a_region_entirely_outside_is_rejected() {
        assert_eq!(clip_to(PxRect::new(3000, 3000, 100, 100), DESKTOP), None);
    }

    #[test]
    fn a_stray_click_is_not_a_region() {
        assert_eq!(clip_to(PxRect::new(100, 100, 0, 0), DESKTOP), None);
        assert_eq!(clip_to(PxRect::new(100, 100, 4, 200), DESKTOP), None);
        assert_eq!(clip_to(PxRect::new(100, 100, 200, 4), DESKTOP), None);
        // Exactly at the minimum is allowed.
        assert!(clip_to(PxRect::new(100, 100, MIN_REGION, MIN_REGION), DESKTOP).is_some());
    }

    #[test]
    fn an_image_within_the_limit_is_not_scaled() {
        assert_eq!(ocr_scale(1000, 500, 2600), None);
        assert_eq!(ocr_scale(2600, 2600, 2600), None);
    }

    #[test]
    fn an_oversized_image_is_scaled_by_its_longest_edge() {
        // The engine refuses anything past the limit outright, so a wide selection has to
        // be scaled rather than dropped.
        let scale = ocr_scale(5200, 400, 2600).unwrap();
        assert!((scale - 0.5).abs() < 1e-6);
        assert!((5200.0 * scale).round() as u32 <= 2600);

        let tall = ocr_scale(400, 7800, 2600).unwrap();
        assert!((tall - (2600.0 / 7800.0)).abs() < 1e-6);
    }

    #[test]
    fn degenerate_sizes_do_not_divide_by_zero() {
        assert_eq!(ocr_scale(0, 100, 2600), None);
        assert_eq!(ocr_scale(100, 0, 2600), None);
        assert_eq!(ocr_scale(100, 100, 0), None);
    }

    #[test]
    fn recognised_text_is_tidied() {
        assert_eq!(tidy("  hello   there \n world  "), "hello there world");
        assert_eq!(tidy(""), "");
        assert_eq!(tidy("   "), "");
        assert_eq!(tidy("one"), "one");
    }

    #[test]
    fn tidying_does_not_mangle_non_latin_text() {
        assert_eq!(tidy("日本語  テキスト"), "日本語 テキスト");
    }
}
