//! The region selector: a full-desktop window you drag a rectangle on.
//!
//! Unlike the notch and the dock this one *wants* input, so it is a normal window rather
//! than a click-through overlay. That makes it the one window in the project that would
//! be a disaster to leave on screen, so it has three ways out: releasing the mouse,
//! pressing Escape, and a timeout.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use egui::{
    Color32, Context, CursorIcon, Rect, Stroke, Ui, ViewportBuilder, ViewportClass, ViewportId,
};

use crate::platform::{self, PxRect};

/// How long the selector may stay up with nothing happening. A full-desktop window that
/// outlived its purpose would be unusable, and the hotkey can fire while the machine is
/// locked or a full-screen application has the input.
const TIMEOUT_SECS: u64 = 30;

#[derive(Default)]
struct Drag {
    /// Press position in physical screen pixels, if a drag is under way.
    start: Option<(i32, i32)>,
    current: Option<(i32, i32)>,
    /// The finished region, waiting to be collected by the app.
    result: Option<PxRect>,
}

pub struct Selection {
    active: Arc<AtomicBool>,
    drag: Arc<Mutex<Drag>>,
    opened_at: Option<Instant>,
}

impl Selection {
    pub fn new() -> Self {
        Self { active: Arc::new(AtomicBool::new(false)), drag: Arc::default(), opened_at: None }
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    /// Opens the selector. Ignored if it is already up, so a repeated hotkey press does
    /// not restart the drag halfway through.
    pub fn begin(&mut self) {
        if self.is_active() {
            return;
        }
        if let Ok(mut drag) = self.drag.lock() {
            *drag = Drag::default();
        }
        self.active.store(true, Ordering::Release);
        self.opened_at = Some(Instant::now());
    }

    pub fn cancel(&mut self) {
        self.active.store(false, Ordering::Release);
        self.opened_at = None;
    }

    /// The region the user selected, once. Closes the selector.
    pub fn take_region(&mut self) -> Option<PxRect> {
        let region = self.drag.lock().ok()?.result.take()?;
        self.cancel();
        Some(region)
    }

    /// Shows the selector while it is open. Call every frame.
    pub fn show(&mut self, ctx: &Context) {
        if !self.is_active() {
            return;
        }
        if self.opened_at.is_some_and(|t| t.elapsed().as_secs() >= TIMEOUT_SECS) {
            self.cancel();
            return;
        }

        let desktop = platform::virtual_screen();
        let scale = ctx.pixels_per_point().max(0.5);

        let builder = ViewportBuilder::default()
            .with_title("Notchify Capture")
            .with_inner_size([desktop.w as f32 / scale, desktop.h as f32 / scale])
            .with_position([desktop.x as f32 / scale, desktop.y as f32 / scale])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top()
            .with_taskbar(false);

        let drag = Arc::clone(&self.drag);
        let active = Arc::clone(&self.active);

        ctx.show_viewport_deferred(
            ViewportId::from_hash_of("notchify-capture"),
            builder,
            move |ui, class| {
                if class == ViewportClass::EmbeddedWindow {
                    active.store(false, Ordering::Release);
                    return;
                }
                if let Ok(mut drag) = drag.lock() {
                    frame(ui, &mut drag, &active, desktop);
                }
            },
        );
    }
}

fn frame(ui: &mut Ui, drag: &mut Drag, active: &AtomicBool, desktop: PxRect) {
    let ctx = ui.ctx().clone();
    ctx.set_cursor_icon(CursorIcon::Crosshair);

    if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.viewport().close_requested()) {
        drag.start = None;
        drag.current = None;
        active.store(false, Ordering::Release);
        return;
    }

    // Physical screen coordinates throughout, because that is what the capture needs and
    // what the cursor is reported in. The window spans the whole desktop, so the only
    // conversion is the desktop's own origin.
    let cursor = platform::cursor_pos();
    let pressed = ctx.input(|i| i.pointer.primary_pressed());
    let down = ctx.input(|i| i.pointer.primary_down());
    let released = ctx.input(|i| i.pointer.primary_released());

    if pressed {
        drag.start = cursor;
    }
    if down || released {
        drag.current = cursor;
    }

    if released {
        if let (Some(a), Some(b)) = (drag.start, drag.current) {
            drag.result = super::clip_to(super::normalise(a, b), desktop);
        }
        drag.start = None;
        drag.current = None;
        // The app notices `result` and closes the selector; closing here as well would
        // race it and drop the region.
        if drag.result.is_none() {
            active.store(false, Ordering::Release);
        }
    }

    paint(ui, drag, desktop);
    ctx.request_repaint();
}

fn paint(ui: &mut Ui, drag: &Drag, desktop: PxRect) {
    // The root `Ui` of a viewport spans the whole window.
    let full = ui.max_rect();
    let painter = ui.painter();

    // Dim everything, so it is obvious the desktop is not interactive right now.
    painter.rect_filled(full, 0, Color32::from_black_alpha(90));

    let (Some(a), Some(b)) = (drag.start, drag.current) else {
        return;
    };
    let region = super::normalise(a, b);
    let scale = ui.ctx().pixels_per_point().max(0.5);

    // Window coordinates: physical, minus the desktop's origin, in logical points.
    let rect = Rect::from_min_size(
        egui::pos2((region.x - desktop.x) as f32 / scale, (region.y - desktop.y) as f32 / scale),
        egui::vec2(region.w as f32 / scale, region.h as f32 / scale),
    );

    // Undim the selection by painting it back towards white, since egui cannot cut a
    // hole in what has already been drawn.
    painter.rect_filled(rect, 0, Color32::from_white_alpha(26));
    painter.rect_stroke(
        rect,
        0,
        Stroke::new(1.0, Color32::from_rgb(0x7A, 0xA2, 0xF7)),
        egui::StrokeKind::Inside,
    );

    painter.text(
        rect.left_top() - egui::vec2(0.0, 6.0),
        egui::Align2::LEFT_BOTTOM,
        format!("{} x {}", region.w, region.h),
        egui::FontId::proportional(12.0),
        Color32::from_white_alpha(220),
    );
}
