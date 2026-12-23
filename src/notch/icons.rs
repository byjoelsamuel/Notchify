//! Transport icons drawn as shapes rather than glyphs.
//!
//! egui's bundled fonts do not reliably carry the media control codepoints, and a
//! missing glyph renders as a tofu box — on the one control the panel most needs to be
//! legible. Four triangles and a few rectangles are cheap and always render.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

fn triangle(painter: &Painter, tip: Pos2, back_x: f32, half_h: f32, color: Color32) {
    painter.add(Shape::convex_polygon(
        vec![Pos2::new(back_x, tip.y - half_h), Pos2::new(back_x, tip.y + half_h), tip],
        color,
        Stroke::NONE,
    ));
}

/// A right-pointing play triangle inscribed in `rect`.
pub fn play(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let h = rect.height() * 0.42;
    let w = rect.width() * 0.38;
    triangle(painter, Pos2::new(c.x + w, c.y), c.x - w * 0.7, h, color);
}

/// Two vertical bars.
pub fn pause(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let h = rect.height() * 0.40;
    let bar = rect.width() * 0.16;
    let gap = rect.width() * 0.16;
    for dir in [-1.0f32, 1.0] {
        let x = c.x + dir * (gap * 0.5 + bar * 0.5);
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(x, c.y), Vec2::new(bar, h * 2.0)),
            bar * 0.3,
            color,
        );
    }
}

/// Skip-forward: two triangles and a bar, the mirror of `previous`.
pub fn next(painter: &Painter, rect: Rect, color: Color32) {
    skip(painter, rect, color, 1.0);
}

pub fn previous(painter: &Painter, rect: Rect, color: Color32) {
    skip(painter, rect, color, -1.0);
}

fn skip(painter: &Painter, rect: Rect, color: Color32, dir: f32) {
    let c = rect.center();
    let h = rect.height() * 0.34;
    let w = rect.width() * 0.22;
    let bar = rect.width() * 0.10;

    // Two chevrons, then the end bar they run into.
    for i in 0..2 {
        let offset = (i as f32 - 0.5) * w * 1.6;
        let tip_x = c.x + dir * (offset + w);
        triangle(painter, Pos2::new(tip_x, c.y), c.x + dir * offset - dir * w * 0.0, h, color);
    }
    let bar_x = c.x + dir * (w * 2.1);
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(bar_x, c.y), Vec2::new(bar, h * 2.0)),
        bar * 0.4,
        color,
    );
}

/// A pin, for the control that holds the notch open.
pub fn pin(painter: &Painter, rect: Rect, color: Color32, filled: bool) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.26;
    let stroke = Stroke::new(1.6, color);
    if filled {
        painter.circle_filled(c - Vec2::new(0.0, r * 0.35), r, color);
    } else {
        painter.circle_stroke(c - Vec2::new(0.0, r * 0.35), r, stroke);
    }
    painter.line_segment([c + Vec2::new(0.0, r * 0.5), c + Vec2::new(0.0, r * 1.8)], stroke);
}

/// Three stacked lines: the clipboard view toggle.
pub fn list(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let half_w = rect.width() * 0.28;
    let gap = rect.height() * 0.18;
    for i in -1..=1 {
        let y = c.y + i as f32 * gap;
        painter.line_segment(
            [Pos2::new(c.x - half_w, y), Pos2::new(c.x + half_w, y)],
            Stroke::new(1.4, color),
        );
    }
}

/// A musical note: the media view toggle.
pub fn note(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let h = rect.height() * 0.30;
    let stem_x = c.x + rect.width() * 0.14;
    painter.line_segment(
        [Pos2::new(stem_x, c.y - h), Pos2::new(stem_x, c.y + h * 0.6)],
        Stroke::new(1.4, color),
    );
    // The flag, and the head hanging off the bottom of the stem.
    painter.line_segment(
        [Pos2::new(stem_x, c.y - h), Pos2::new(stem_x + rect.width() * 0.16, c.y - h * 0.5)],
        Stroke::new(1.4, color),
    );
    painter.circle_filled(Pos2::new(stem_x - rect.width() * 0.10, c.y + h * 0.6), 2.2, color);
}

/// A magnifier, for the launcher.
pub fn search(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width() * 0.22;
    let centre = c - egui::Vec2::splat(r * 0.3);
    painter.circle_stroke(centre, r, Stroke::new(1.4, color));
    // The handle runs out of the glass at the usual forty-five degrees.
    let start = centre + egui::Vec2::splat(r * 0.72);
    let end = centre + egui::Vec2::splat(r * 1.55);
    painter.line_segment([start, end], Stroke::new(1.4, color));
}
