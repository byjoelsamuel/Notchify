//! The dock window.
//!
//! A second viewport, bottom-centred, built the same way as the notch: created once at
//! its full size and clipped with `SetWindowRgn` to whatever shape the magnification
//! currently calls for. Nothing is resized while the icons are moving, and the screen
//! below the dock stays clickable because the region does not cover it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Rect, Sense, Ui, Vec2, ViewportBuilder,
    ViewportClass, ViewportId,
};

use crate::anim::Spring;
use crate::config::Config;
use crate::platform::{self, PxRect};

use super::{layout, DockBridge, DockItem, Slot};

/// The window's title, which is also how its `HWND` is found: eframe does not expose the
/// raw handle of a child viewport.
const TITLE: &str = "Notchify Dock";

/// Vertical padding inside the dock window, above and below the icons.
const PAD_Y: f32 = 8.0;
/// How close to the bottom edge the cursor must come to reveal the dock, in points.
const REVEAL_SLACK: f32 = 3.0;
/// Extra reach once it is open, so it does not shut on the way to an icon.
const LEAVE_SLACK: f32 = 24.0;

/// State the viewport callback owns. It cannot borrow the app, so everything it touches
/// lives behind this one lock.
struct State {
    hwnd: Option<isize>,
    styled: bool,
    /// Uploaded icons, keyed by executable path. `load_texture` allocates on every call
    /// rather than caching by name, so without this every icon is re-uploaded per frame.
    textures: HashMap<String, egui::TextureHandle>,
    items: Vec<DockItem>,
    open: Spring,
    last_frame: Instant,
    last_region: Option<PxRect>,
    /// Reported once, not on every frame the shape changes.
    region_reported: bool,
    config: Config,
}

pub struct Dock {
    bridge: Arc<DockBridge>,
    state: Arc<Mutex<State>>,
}

impl Dock {
    pub fn new(config: &Config) -> Self {
        Self {
            bridge: Arc::new(DockBridge::spawn()),
            state: Arc::new(Mutex::new(State {
                hwnd: None,
                styled: false,
                textures: HashMap::new(),
                items: Vec::new(),
                open: Spring::with_constants(0.0, 210.0, 28.0),
                last_frame: Instant::now(),
                last_region: None,
                region_reported: false,
                config: config.clone(),
            })),
        }
    }

    pub fn set_config(&self, config: &Config) {
        if let Ok(mut state) = self.state.lock() {
            state.config = config.clone();
        }
    }

    /// Shows the dock viewport. Call every frame while the dock is enabled.
    pub fn show(&self, ctx: &Context) {
        let bridge = Arc::clone(&self.bridge);
        let state = Arc::clone(&self.state);

        // Sized for the widest the row can ever get, because the window is never
        // resized: only the region inside it changes. The work area rather than the whole
        // screen, so the dock sits above the taskbar rather than under it.
        let screen = platform::primary_work_area();
        let scale = ctx.pixels_per_point().max(0.5);
        let logical_w = screen.w as f32 / scale;
        let height = {
            let config = state.lock().map(|s| s.config.clone()).unwrap_or_default();
            config.dock_icon_size + config.dock_magnify + PAD_Y * 2.0
        };
        let y = screen.h as f32 / scale - height;

        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([logical_w, height])
            .with_min_inner_size([logical_w, height])
            .with_position([screen.x as f32 / scale, y])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top()
            .with_taskbar(false);

        ctx.show_viewport_deferred(
            ViewportId::from_hash_of("notchify-dock"),
            builder,
            move |ui, class| {
                if class == ViewportClass::EmbeddedWindow {
                    return;
                }
                if let Ok(mut state) = state.lock() {
                    frame(ui, &mut state, &bridge);
                }
            },
        );
    }
}

fn frame(ui: &mut Ui, state: &mut State, bridge: &DockBridge) {
    let ctx = ui.ctx().clone();
    attach(state);

    let now = Instant::now();
    let dt_ms = (now - state.last_frame).as_secs_f32() * 1000.0;
    state.last_frame = now;

    state.items = bridge.items();

    let scale = ctx.pixels_per_point().max(0.5);
    let screen = platform::primary_work_area();
    let config = state.config.clone();

    // Reveal from the global cursor position, for the same reason the notch does: a
    // region-clipped window sees no pointer outside its shape.
    let cursor = platform::cursor_pos();
    let want_open = cursor.is_some_and(|(cx, cy)| {
        let open_now = state.open.value > 0.02;
        let slack = if open_now { LEAVE_SLACK } else { REVEAL_SLACK } * scale;
        // The work area's bottom edge. The cursor can still travel below it, over the
        // taskbar, which is where the reach has to start from.
        let bottom = (screen.y + screen.h) as f32;
        let dock_top = bottom - (config.dock_icon_size + config.dock_magnify + PAD_Y * 2.0) * scale;
        let y_ok =
            if open_now { cy as f32 >= dock_top - slack } else { cy as f32 >= bottom - slack };
        y_ok && cx >= screen.x && cx <= screen.x + screen.w
    });
    state.open.set_target(if want_open { 1.0 } else { 0.0 });
    state.open.step(dt_ms);

    let openness = state.open.value;
    let count = state.items.len();

    // Laid out in the window's own coordinates: the window spans the whole screen width,
    // so its centre is the screen's centre.
    let window_w = screen.w as f32 / scale;
    let cursor_x = cursor.filter(|_| openness > 0.5).map(|(cx, _)| (cx - screen.x) as f32 / scale);
    let slots = layout(
        count,
        window_w * 0.5,
        config.dock_icon_size,
        config.dock_gap,
        cursor_x,
        config.dock_radius,
        config.dock_magnify,
    );

    sync_region(state, &slots, scale, openness, &config);

    if openness <= 0.01 || slots.is_empty() {
        // Nothing visible, so nothing to paint. Keep ticking only while the spring is
        // still settling.
        if !state.open.at_rest() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        return;
    }

    // `no_frame`: the dock paints its own shape over the acrylic, so a panel background
    // would sit on top of the blur.
    egui::CentralPanel::no_frame()
        .show(ui, |ui| paint(ui, state, bridge, &slots, openness, &config));

    if !state.open.at_rest() || cursor_x.is_some() {
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}

/// One-time Win32 setup, once the window exists to be found.
fn attach(state: &mut State) {
    if state.styled {
        return;
    }
    let Some(hwnd) = state.hwnd.or_else(|| platform::find_own_window(TITLE)) else { return };
    state.hwnd = Some(hwnd);
    platform::make_overlay_window(hwnd);
    let transparent = platform::apply_acrylic(hwnd, state.config.acrylic_tint);
    state.styled = true;
    crate::diag::diag!(
        "dock attached hwnd {hwnd:#x}; transparency {}",
        if transparent { "on" } else { "REFUSED by the compositor" }
    );
}

/// Clips the window to the row's bounding box, so the rest of the bottom of the screen
/// stays clickable.
fn sync_region(state: &mut State, slots: &[Slot], scale: f32, openness: f32, config: &Config) {
    let Some(hwnd) = state.hwnd else { return };

    let region = if openness <= 0.01 || slots.is_empty() {
        // Zero width: the dock is reached through the global cursor position, so it needs
        // no trigger strip of its own and should block nothing while hidden.
        PxRect::new(0, 0, 0, 0)
    } else {
        let left = slots.first().map(|s| s.centre - s.size * 0.5).unwrap_or(0.0) - PAD_Y;
        let right = slots.last().map(|s| s.centre + s.size * 0.5).unwrap_or(0.0) + PAD_Y;
        let full_h = config.dock_icon_size + config.dock_magnify + PAD_Y * 2.0;
        // Slides up out of the bottom edge as it opens.
        let visible_h = full_h * openness;
        PxRect::new(
            (left * scale).round() as i32,
            ((full_h - visible_h) * scale).round() as i32,
            ((right - left) * scale).round() as i32,
            (visible_h * scale).round() as i32,
        )
    };

    if state.last_region == Some(region) {
        return;
    }
    let shaped = if region.w == 0 || region.h == 0 {
        platform::clip_to_rounded_rect(hwnd, PxRect::new(0, 0, 0, 0), 0)
    } else {
        platform::clip_to_rounded_rect(hwnd, region, (14.0 * scale).round() as i32)
    };
    if !state.region_reported {
        state.region_reported = true;
        crate::diag::diag!(
            "dock first shape {}x{}: {}",
            region.w,
            region.h,
            if shaped { "applied" } else { "REFUSED, so the dock window stays a full-width bar" }
        );
    }
    state.last_region = Some(region);
}

fn paint(
    ui: &mut Ui,
    state: &mut State,
    bridge: &DockBridge,
    slots: &[Slot],
    openness: f32,
    config: &Config,
) {
    let full_h = config.dock_icon_size + config.dock_magnify + PAD_Y * 2.0;
    let baseline = full_h - PAD_Y + (1.0 - openness) * full_h;
    let alpha = openness.clamp(0.0, 1.0);

    let items: Vec<DockItem> = state.items.clone();
    let painter = ui.painter().clone();
    let mut activate: Option<isize> = None;
    let mut tooltip: Option<(f32, String)> = None;

    for (index, slot) in slots.iter().enumerate() {
        let Some(item) = items.get(index) else { continue };

        // Icons sit on the baseline and grow upwards, the way a magnifying dock does.
        let rect = Rect::from_min_size(
            egui::pos2(slot.centre - slot.size * 0.5, baseline - slot.size),
            Vec2::splat(slot.size),
        );
        let resp = ui.interact(rect, ui.scope_id().with(("dock", index)), Sense::click());

        match texture(state, bridge, ui.ctx(), &item.exe_path) {
            Some(id) => {
                painter.image(
                    id,
                    rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::from_white_alpha((alpha * 255.0) as u8),
                );
            }
            // No icon could be read, so the first letter of the application name stands
            // in rather than leaving a hole in the row.
            None => {
                painter.rect_filled(
                    rect.shrink(slot.size * 0.12),
                    CornerRadius::same(8),
                    Color32::from_rgba_unmultiplied(0x3A, 0x3A, 0x46, (alpha * 220.0) as u8),
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    item.label.chars().next().unwrap_or('?').to_uppercase().to_string(),
                    FontId::proportional(slot.size * 0.44),
                    Color32::from_white_alpha((alpha * 230.0) as u8),
                );
            }
        }

        // A dot under each icon, two for several windows, as a running indicator.
        let dots = item.hwnds.len().min(2);
        for d in 0..dots {
            let spread = if dots > 1 { 4.0 } else { 0.0 };
            let x = slot.centre - spread + d as f32 * spread * 2.0;
            painter.circle_filled(
                egui::pos2(x, baseline + 3.0),
                1.6,
                Color32::from_white_alpha((alpha * 190.0) as u8),
            );
        }

        if resp.hovered() {
            tooltip = Some((slot.centre, item.label.clone()));
        }
        if resp.clicked() {
            activate = item.hwnds.first().copied();
        }
    }

    if let Some((x, label)) = tooltip {
        let top = baseline - config.dock_icon_size - config.dock_magnify - 2.0;
        painter.text(
            egui::pos2(x, top),
            Align2::CENTER_BOTTOM,
            label,
            FontId::proportional(11.0),
            Color32::from_white_alpha((alpha * 220.0) as u8),
        );
    }

    if let Some(hwnd) = activate {
        bridge.activate(hwnd);
    }
}

/// Uploads an icon once and reuses the handle.
fn texture(
    state: &mut State,
    bridge: &DockBridge,
    ctx: &Context,
    exe_path: &str,
) -> Option<egui::TextureId> {
    if let Some(handle) = state.textures.get(exe_path) {
        return Some(handle.id());
    }
    let icon = bridge.icon(exe_path)?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let handle = ctx.load_texture(format!("dock-{exe_path}"), image, egui::TextureOptions::LINEAR);
    let id = handle.id();
    state.textures.insert(exe_path.to_owned(), handle);
    Some(id)
}
