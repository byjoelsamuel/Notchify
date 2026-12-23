//! The glass material, shared by the notch, the dock and the launcher.
//!
//! Three things make a surface read as glass rather than a flat translucent rectangle: a
//! body you can see through, a specular rim that is brightest where light would land, and
//! a falloff under that rim so the body has thickness. The compositor supplies the first
//! through acrylic; this module paints the other two.
//!
//! Lives at the crate root beside `anim`, because all three surfaces use it and none of
//! them owns it.

use egui::{Color32, Rect, Stroke, Ui};

/// Where the light comes from, as a fraction of the surface's height.
///
/// Above the surface and slightly in front, which is where a screen's own light appears
/// to come from and what every glass material on a desktop assumes. Changing this changes
/// the character of every surface at once, which is the point of it being one constant.
const LIGHT_TOP: f32 = 0.0;

/// The specular falloff, as (where the band starts down the surface, how bright the rim
/// is there). Four bands, because the falloff stops reading as stepped at the sizes these
/// surfaces are drawn at and each band costs a draw call.
const RIM: [(f32, u8); 4] = [(LIGHT_TOP, 58), (0.18, 34), (0.45, 16), (0.75, 7)];

/// How far the inner falloff reaches below the top edge, in points.
const FALLOFF_DEPTH: f32 = 3.0;

/// Superellipse exponent. 4 gives corners noticeably fuller than a circle without the
/// outline starting to look like a rectangle with bevelled corners, which is where higher
/// exponents end up.
const SQUIRCLE_N: f32 = 4.0;

/// Points per corner. The corners these surfaces use are 8 to 20 points across, so eight
/// segments put a vertex every two or three points and the outline reads as a curve.
const CORNER_STEPS: usize = 8;

/// The outline of a squircle, clockwise from the top-left corner, as plain coordinates.
///
/// A continuous-curvature corner rather than a circular one, which is most of why Apple's
/// glass reads as Apple: the curve starts bending further from the corner and is fuller
/// at its midpoint, so there is no visible join where the arc meets the straight edge.
///
/// Returned as bare tuples rather than egui points because the Win32 clip region needs
/// the same outline: a window clipped to a circular corner would shear the fuller
/// squircle off at all four corners, so both have to be generated from one place.
pub fn squircle_outline(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Vec<(f32, f32)> {
    // Past half the shorter side the corners would overlap and the outline would fold
    // through itself, which Win32 renders as a region with holes in it.
    let r = radius.max(0.0).min(w.min(h) * 0.5);
    if w <= 0.0 || h <= 0.0 || !(x + y + w + h + r).is_finite() {
        return Vec::new();
    }

    // Each corner's centre, and the direction its arc sweeps, in order around the shape.
    let corners = [
        (x + r, y + r, -1.0, -1.0),       // top-left
        (x + w - r, y + r, 1.0, -1.0),    // top-right
        (x + w - r, y + h - r, 1.0, 1.0), // bottom-right
        (x + r, y + h - r, -1.0, 1.0),    // bottom-left
    ];

    let mut out = Vec::with_capacity(CORNER_STEPS * 4 + 4);
    for (index, (cx, cy, sx, sy)) in corners.into_iter().enumerate() {
        for step in 0..=CORNER_STEPS {
            // Walk the quarter arc outward from the vertical edge on the way in and the
            // horizontal edge on the way out, so consecutive corners join on a straight
            // edge rather than doubling a vertex.
            let t = step as f32 / CORNER_STEPS as f32;
            let angle = t * std::f32::consts::FRAC_PI_2;
            // |u|^(2/n) + |v|^(2/n) = 1 traced parametrically. With n = 4 the exponent is
            // 0.5, which puts the arc midpoint at 0.84r from the centre where a circle
            // would put it at 0.71r.
            let e = 2.0 / SQUIRCLE_N;
            // Alternating, so every corner sweeps the same way round the shape. Using one
            // pairing for all four makes consecutive corners start and finish on opposite
            // edges, and the outline folds through itself into a bowtie — which Win32
            // turns into a region with holes rather than refusing it.
            // Clamped to zero before the fractional power: `cos(FRAC_PI_2)` in f32 is a
            // tiny *negative* number rather than exactly zero, and a negative base raised
            // to 0.5 is NaN — which would put a NaN vertex at the end of every other
            // corner arc and hand Win32 a polygon it cannot make a region from.
            let (sin, cos) = (angle.sin().max(0.0).powf(e), angle.cos().max(0.0).powf(e));
            let (u, v) = if index % 2 == 0 { (cos, sin) } else { (sin, cos) };
            out.push((cx + sx * r * u, cy + sy * r * v));
        }
    }
    out
}

/// How far into the surface the edge still bends what is behind it, as a multiple of the
/// corner radius. Glass bends light at its curve and is flat in the middle, so past this
/// the backdrop shows through undisplaced.
const REFRACTION_BAND: f32 = 1.5;

/// How many pixels the rim pulls the backdrop in by, at the very edge.
pub const REFRACTION_STRENGTH: f32 = 7.0;

/// Where to sample the backdrop from, for the pixel at `(x, y)`.
///
/// Returns an offset pointing *inward*: the rim shows a compressed copy of what is behind
/// the middle of the surface, which is what a thick glass edge does to the view through
/// it. Both axes are displaced independently, so a corner bends diagonally rather than
/// picking whichever edge happens to be nearer by a fraction of a pixel.
pub fn edge_offset(x: usize, y: usize, w: usize, h: usize, band: f32, strength: f32) -> (f32, f32) {
    if w == 0 || h == 0 || !(band.is_finite() && strength.is_finite()) || band <= 0.0 {
        return (0.0, 0.0);
    }
    let (left, top) = (x as f32, y as f32);
    let right = w.saturating_sub(1).saturating_sub(x) as f32;
    let bottom = h.saturating_sub(1).saturating_sub(y) as f32;

    // Squared falloff: glass bends sharply at the rim and barely at all a few pixels in.
    // A linear ramp smears the displacement across the whole band and reads as a blur.
    let ramp = |d: f32| if d < band { (1.0 - d / band).powi(2) * strength } else { 0.0 };

    let dx = left.min(right);
    let dy = top.min(bottom);
    let fx = if left < right { ramp(dx) } else { -ramp(dx) };
    let fy = if top < bottom { ramp(dy) } else { -ramp(dy) };
    (fx, fy)
}

/// Bends a captured backdrop through the glass edge.
///
/// `src` is straight RGBA of exactly `w` by `h`, as captured from the screen behind the
/// surface. The result is the same size, ready to upload as a texture and draw underneath
/// the glass body.
///
/// This is done on the CPU rather than in a shader on purpose. Refraction needs the
/// backdrop, and an always-on-top window cannot read what the compositor put behind it,
/// so the backdrop has to be captured — and a capture is taken once when the surface
/// opens, not per frame. Once the source is static, a shader buys nothing a single pass
/// over the pixels does not: a panel is around 96k pixels, which costs well under a
/// millisecond in release, once per open. The alternative was several hundred lines of GL
/// setup whose shader could not be checked without running the overlay.
///
/// shortcut: the backdrop is frozen at the moment the surface opened, so anything moving
/// behind it — video, a scrolling page — refracts a stale image. Upgrade to a GL callback
/// sampling a live capture if that ever reads as wrong.
pub fn refract(src: &[u8], w: usize, h: usize, corner: f32, strength: f32) -> Vec<u8> {
    if w == 0 || h == 0 || src.len() < w * h * 4 || !corner.is_finite() {
        return Vec::new();
    }
    let band = (corner.max(1.0) * REFRACTION_BAND).min(w.min(h) as f32 * 0.5);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (ox, oy) = edge_offset(x, y, w, h, band, strength);
            let sx = (x as f32 + ox).clamp(0.0, (w - 1) as f32) as usize;
            let sy = (y as f32 + oy).clamp(0.0, (h - 1) as f32) as usize;
            let from = (sy * w + sx) * 4;
            let to = (y * w + x) * 4;
            out[to..to + 4].copy_from_slice(&src[from..from + 4]);
        }
    }
    out
}

/// The rim brightness at a point `t` of the way down the surface.
///
/// Separated from the painting so the falloff can be tested: a rim that brightens towards
/// the bottom, or jumps, is invisible in a screenshot of a dark panel but obvious here.
pub fn rim_alpha(t: f32) -> u8 {
    if !t.is_finite() {
        return 0;
    }
    let t = t.clamp(0.0, 1.0);
    // The last band whose start is at or above `t`. Bands are ordered, so the first one
    // that starts below `t` means the previous one owns it.
    RIM.iter().take_while(|(start, _)| *start <= t).last().map_or(0, |(_, alpha)| *alpha)
}

/// Paints the glass body and its rim.
///
/// `body` is the fill colour including its alpha: the caller owns how transparent the
/// surface is, because that depends on whether the compositor gave it acrylic, which this
/// module has no way to know.
pub fn surface(ui: &Ui, rect: Rect, corner: u8, body: Color32) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let outline = |inset: f32| -> Vec<egui::Pos2> {
        squircle_outline(
            rect.left() + inset,
            rect.top() + inset,
            rect.width() - inset * 2.0,
            rect.height() - inset * 2.0,
            f32::from(corner) - inset,
        )
        .into_iter()
        .map(|(x, y)| egui::pos2(x, y))
        .collect()
    };

    let body_shape = outline(0.0);
    if body_shape.is_empty() {
        return;
    }
    ui.painter_at(rect).add(egui::Shape::convex_polygon(body_shape.clone(), body, Stroke::NONE));

    // The rim is painted as one outline stroke per band, each clipped to a horizontal
    // slice of the surface. egui strokes a shape in a single uniform colour, so the
    // alternative is a per-vertex mesh along the outline: four clipped strokes give the
    // same lit-from-above falloff without the vertex maths, and because each is the whole
    // outline they follow the squircle's corner for free.
    for (index, (start, _)) in RIM.iter().enumerate() {
        let end = RIM.get(index + 1).map_or(1.0, |(next, _)| *next);
        let band = Rect::from_min_max(
            egui::pos2(rect.left(), rect.top() + rect.height() * start),
            egui::pos2(rect.right(), rect.top() + rect.height() * end),
        );
        // Through `rim_alpha` rather than straight off the table, so the falloff the tests
        // check is the falloff that actually gets painted.
        let alpha = &rim_alpha(*start);
        ui.painter_at(band).add(egui::Shape::convex_polygon(
            body_shape.clone(),
            Color32::TRANSPARENT,
            Stroke::new(1.0, Color32::from_white_alpha(*alpha)),
        ));
    }

    // A falloff just inside the top edge, so the surface reads as a slab with thickness
    // rather than a fill with a line on it. Inset outlines rather than a horizontal
    // gradient band, because an inset outline keeps following the corner where a band
    // would cut straight across it.
    let depth = FALLOFF_DEPTH.min(rect.height() * 0.25);
    let lit =
        Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + rect.height() * 0.5));
    let painter = ui.painter_at(lit);
    let mut inset = 1.0;
    while inset <= depth {
        let fade = 1.0 - inset / (depth + 1.0);
        let shape = outline(inset);
        if shape.is_empty() {
            break;
        }
        painter.add(egui::Shape::convex_polygon(
            shape,
            Color32::TRANSPARENT,
            Stroke::new(1.0, Color32::from_white_alpha((14.0 * fade) as u8)),
        ));
        inset += 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cross product of the turns at each vertex. A convex outline traced one way round
    /// gives the same sign throughout; a fold reverses somewhere.
    fn turns(points: &[(f32, f32)]) -> Vec<f32> {
        (0..points.len())
            .map(|i| {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                let c = points[(i + 2) % points.len()];
                (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
            })
            .collect()
    }

    #[test]
    fn the_outline_traces_one_way_round_without_folding() {
        // The bug this exists for: pairing sin and cos the same way for every corner
        // makes the top-left arc finish on the left edge while the top-right arc starts
        // on the right, so the outline crosses itself into a bowtie.
        let points = squircle_outline(0.0, 0.0, 200.0, 80.0, 16.0);
        assert!(!points.is_empty());
        let signs: Vec<f32> = turns(&points).into_iter().filter(|t| t.abs() > 1e-3).collect();
        assert!(
            signs.iter().all(|t| t.is_sign_positive())
                || signs.iter().all(|t| t.is_sign_negative()),
            "the outline reverses direction, so it folds through itself"
        );
    }

    #[test]
    fn the_outline_stays_inside_its_rectangle() {
        let points = squircle_outline(10.0, 20.0, 100.0, 60.0, 14.0);
        for (x, y) in points {
            assert!((10.0..=110.0).contains(&x), "x {x} escaped");
            assert!((20.0..=80.0).contains(&y), "y {y} escaped");
        }
    }

    #[test]
    fn the_corner_is_fuller_than_a_circular_one() {
        // The whole point of a squircle. At the arc midpoint a circle sits 0.71r from the
        // corner centre; the superellipse sits further out, hugging the corner.
        let r = 20.0f32;
        let points = squircle_outline(0.0, 0.0, 200.0, 200.0, r);
        let centre = (r, r);
        // Only the top-left corner's own arc, which is the first run of points. Measuring
        // every point would find the far corner of the rectangle instead.
        let nearest = points
            .iter()
            .take(CORNER_STEPS + 1)
            .map(|(x, y)| ((x - centre.0).powi(2) + (y - centre.1).powi(2)).sqrt())
            .fold(0.0f32, f32::max);
        // Every point of a circular arc sits exactly r from its centre, so r is the bar.
        assert!(nearest > r * 1.1, "corner at {nearest} is no fuller than a circle's {r}");
        assert!(nearest <= r * 1.42, "corner at {nearest} has gone past the rectangle's own");
    }

    #[test]
    fn an_oversized_radius_cannot_fold_the_corners_together() {
        // Half the shorter side is the most a corner can take. Past it the arcs overlap
        // and the region comes out with holes in it.
        let points = squircle_outline(0.0, 0.0, 40.0, 20.0, 999.0);
        for (x, y) in &points {
            assert!((0.0..=40.0).contains(x) && (0.0..=20.0).contains(y));
        }
        let signs: Vec<f32> = turns(&points).into_iter().filter(|t| t.abs() > 1e-3).collect();
        assert!(
            signs.iter().all(|t| t.is_sign_positive())
                || signs.iter().all(|t| t.is_sign_negative())
        );
    }

    #[test]
    fn a_degenerate_surface_has_no_outline() {
        assert!(squircle_outline(0.0, 0.0, 0.0, 10.0, 4.0).is_empty());
        assert!(squircle_outline(0.0, 0.0, 10.0, -1.0, 4.0).is_empty());
        assert!(squircle_outline(f32::NAN, 0.0, 10.0, 10.0, 4.0).is_empty());
        // A non-finite radius clamps to half the shorter side rather than vanishing: the
        // surface is real and still has to be drawn, it just gets the roundest corner it
        // can take.
        let clamped = squircle_outline(0.0, 0.0, 10.0, 10.0, f32::INFINITY);
        assert!(!clamped.is_empty());
        for (x, y) in clamped {
            assert!((0.0..=10.0).contains(&x) && (0.0..=10.0).contains(&y));
        }
    }

    #[test]
    fn a_square_corner_still_closes_the_shape() {
        // Radius zero is a plain rectangle, and the outline must still be a loop rather
        // than four coincident points.
        let points = squircle_outline(0.0, 0.0, 50.0, 30.0, 0.0);
        assert!(!points.is_empty());
        let xs: Vec<f32> = points.iter().map(|p| p.0).collect();
        let ys: Vec<f32> = points.iter().map(|p| p.1).collect();
        assert_eq!(xs.iter().cloned().fold(f32::MAX, f32::min), 0.0);
        assert_eq!(xs.iter().cloned().fold(f32::MIN, f32::max), 50.0);
        assert_eq!(ys.iter().cloned().fold(f32::MAX, f32::min), 0.0);
        assert_eq!(ys.iter().cloned().fold(f32::MIN, f32::max), 30.0);
    }

    /// A backdrop where every pixel encodes its own position, so a displaced sample can
    /// be traced back to where it came from.
    fn probe(w: usize, h: usize) -> Vec<u8> {
        let mut src = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                src[i] = x as u8;
                src[i + 1] = y as u8;
                src[i + 2] = 0;
                src[i + 3] = 255;
            }
        }
        src
    }

    #[test]
    fn the_middle_of_the_glass_shows_the_backdrop_untouched() {
        // Glass is flat in the middle. Anything else there reads as a lens, not a pane.
        let (w, h) = (80usize, 80usize);
        let out = refract(&probe(w, h), w, h, 8.0, REFRACTION_STRENGTH);
        let i = (40 * w + 40) * 4;
        assert_eq!((out[i], out[i + 1]), (40, 40));
    }

    #[test]
    fn the_rim_pulls_the_backdrop_inward() {
        let (w, h) = (80usize, 80usize);
        let out = refract(&probe(w, h), w, h, 8.0, REFRACTION_STRENGTH);
        // The leftmost pixel of the middle row shows a column from further right, so the
        // edge carries a compressed copy of what is behind the centre.
        let i = (40 * w) * 4;
        assert!(out[i] > 0, "the left rim sampled its own column, so nothing bent");
        // And the right rim pulls the other way.
        let j = (40 * w + (w - 1)) * 4;
        assert!(out[j] < (w - 1) as u8, "the right rim did not bend inward");
    }

    #[test]
    fn refraction_never_samples_outside_the_capture() {
        // Every pixel of a surface smaller than the displacement, which is where an
        // unclamped sample would run off the end of the buffer.
        let (w, h) = (9usize, 5usize);
        let out = refract(&probe(w, h), w, h, 40.0, 50.0);
        assert_eq!(out.len(), w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                assert!(out[i] < w as u8 && out[i + 1] < h as u8, "sampled off the capture");
                assert_eq!(out[i + 3], 255, "alpha was not carried through");
            }
        }
    }

    #[test]
    fn a_corner_bends_on_both_axes() {
        // Picking only the nearer edge makes the corner shear along one axis, which looks
        // like a crease rather than a curve.
        let (ox, oy) = edge_offset(0, 0, 80, 80, 12.0, REFRACTION_STRENGTH);
        assert!(ox > 0.0 && oy > 0.0, "corner bent on one axis only: {ox}, {oy}");
    }

    #[test]
    fn refraction_refuses_a_capture_that_does_not_fit() {
        // A short buffer would otherwise index past its end mid-pass.
        assert!(refract(&[0, 0, 0, 255], 40, 40, 8.0, 4.0).is_empty());
        assert!(refract(&probe(4, 4), 0, 4, 8.0, 4.0).is_empty());
        assert!(refract(&probe(4, 4), 4, 4, f32::NAN, 4.0).is_empty());
    }

    #[test]
    fn the_rim_is_brightest_where_the_light_lands() {
        assert_eq!(rim_alpha(0.0), RIM[0].1);
        assert!(rim_alpha(0.0) > rim_alpha(0.5), "light comes from above");
    }

    #[test]
    fn the_rim_only_ever_fades_going_down() {
        // A rim that brightens again lower down reads as a second light source, which is
        // the thing that makes a glass surface look fake.
        let mut previous = u8::MAX;
        for step in 0..=100 {
            let alpha = rim_alpha(step as f32 / 100.0);
            assert!(alpha <= previous, "rim brightened at {step}: {previous} then {alpha}");
            previous = alpha;
        }
    }

    #[test]
    fn the_rim_is_defined_past_both_ends() {
        // `t` is derived from a spring-driven height, so it overshoots its range.
        assert_eq!(rim_alpha(-1.0), RIM[0].1);
        assert_eq!(rim_alpha(2.0), RIM[RIM.len() - 1].1);
        assert_eq!(rim_alpha(f32::NAN), 0);
    }

    #[test]
    fn the_rim_never_reaches_opaque_white() {
        // A specular that bright stops looking like light on glass and starts looking
        // like a border.
        for (_, alpha) in RIM {
            assert!(alpha < 96, "rim band at {alpha} is a border, not a highlight");
        }
    }
}
