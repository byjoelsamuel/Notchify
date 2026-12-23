//! Drawing the notch. Everything is painted directly rather than built from egui
//! widgets: the panel is a handful of shapes and labels with no layout to speak of, and
//! a painter keeps full control of where each pixel lands.

use egui::{
    Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect,
    Response, Sense, Stroke, TextureId, Ui, Vec2,
};

use super::app::{Action, NotchApp, PanelView};
use super::icons;
use super::layout::Geometry;
use super::text::{ellipsize, mmss};
use crate::lyrics::lrclib::LyricsState;
use crate::lyrics::parse::index_at;
use crate::media::Command;

const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF2, 0xF5);
const TEXT_DIM: Color32 = Color32::from_rgb(0x9A, 0x9A, 0xA4);
const TEXT_FAINT: Color32 = Color32::from_rgb(0x66, 0x66, 0x70);
const ACCENT: Color32 = Color32::from_rgb(0x7A, 0xA2, 0xF7);
const WARN: Color32 = Color32::from_rgb(0xE0, 0x7A, 0x5F);
/// The camera reads hotter than the microphone on purpose: being filmed without
/// noticing is the worse surprise of the two.
const LIVE_CAMERA: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4F);
const LIVE_MIC: Color32 = Color32::from_rgb(0xE0, 0xA0, 0x4A);

/// Font files to load from the system, in the order they should be consulted.
///
/// Segoe UI first, so the panel matches the rest of the desktop; egui's bundled font is
/// perfectly readable but visibly not a Windows font. Then the CJK faces, because neither
/// Segoe UI nor egui's default carries a single Han glyph, and a Japanese or Chinese
/// lyric line renders as a row of empty boxes without them. One font per script: the
/// Han forms genuinely differ between Japanese and Chinese, and whichever is listed first
/// wins for the characters they share.
///
/// The second field is the face index within the file. Windows ships these as TrueType
/// collections, where index 0 is the regular weight.
const FONT_CANDIDATES: [(&str, &str, u32); 9] = [
    ("ui", "C:\\Windows\\Fonts\\segoeui.ttf", 0),
    ("ui", "C:\\Windows\\Fonts\\SegoeUI.ttf", 0),
    // Japanese.
    ("jp", "C:\\Windows\\Fonts\\YuGothR.ttc", 0),
    ("jp", "C:\\Windows\\Fonts\\YuGothM.ttc", 0),
    ("jp", "C:\\Windows\\Fonts\\meiryo.ttc", 0),
    // Simplified and traditional Chinese.
    ("sc", "C:\\Windows\\Fonts\\msyh.ttc", 0),
    ("tc", "C:\\Windows\\Fonts\\msjh.ttc", 0),
    // Korean, which LRCLIB also carries.
    ("kr", "C:\\Windows\\Fonts\\malgun.ttf", 0),
    ("kr", "C:\\Windows\\Fonts\\malgunsl.ttf", 0),
];

/// Loads the desktop's own fonts, with CJK faces chained on as fallbacks.
///
/// Only the first file found for each script is taken, so a machine with both Yu Gothic
/// and Meiryo does not pay for loading two Japanese fonts it will not both use.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut chain: Vec<String> = Vec::new();
    let mut loaded: Vec<&str> = Vec::new();

    for (script, path, index) in FONT_CANDIDATES {
        if loaded.contains(&script) {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else { continue };
        let data = FontData::from_blob(std::sync::Arc::new(bytes), index);
        fonts.font_data.insert(script.into(), data.into());
        chain.push(script.into());
        loaded.push(script);
    }

    if chain.is_empty() {
        // Nothing to add; egui's defaults are already installed.
        return;
    }

    // Ahead of egui's bundled font, which stays on the end as the last resort. That
    // fallback is the whole reason the `default_fonts` feature is enabled: without it
    // the chain below is all there is, and a machine missing these files shows nothing
    // but empty boxes.
    let family = fonts.families.entry(FontFamily::Proportional).or_default();
    for name in chain.into_iter().rev() {
        family.insert(0, name);
    }
    ctx.set_fonts(fonts);
}

/// Paints the whole panel and returns any media command the user asked for.
///
/// eframe hands the app a root `Ui` with no background or margin, which is exactly what
/// a transparent overlay wants — so there is no panel wrapper here.
pub fn draw(ui: &mut Ui, geo: &Geometry, app: &mut NotchApp) -> Action {
    let openness = app.openness();
    let panel = geo.panel_rect(openness);
    let corner = geo.corner(openness);

    {
        // The glass body over the acrylic. When acrylic is unavailable this is all there
        // is, so it carries far more alpha in that case to keep text legible against
        // whatever happens to be behind the window.
        // The art's accent is mixed in at low strength over a dark base. At full
        // strength the panel competes with the cover it sits next to, and light sleeves
        // make the text unreadable.
        // The refracted backdrop goes under the body, so the glass tints it rather than
        // hiding it. No clipping of its own: the window is already clipped to the
        // squircle by its region, so Windows trims whatever falls outside the shape.
        if let Some(texture) = app.backdrop() {
            ui.painter_at(panel).image(
                texture.id(),
                panel,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::from_white_alpha((255.0 * openness) as u8),
            );
        }

        let base = tint_base(app);
        let alpha = if app.acrylic_ok() { 90 } else { 235 };
        let fill = Color32::from_rgba_unmultiplied(base[0], base[1], base[2], alpha);
        crate::glass::surface(ui, panel, corner as u8, fill);
    }

    // Cross-fade: the collapsed pill fades out over the first part of the animation and
    // the expanded body fades in over the last, so neither is ever drawn at a size it
    // was not designed for.
    let collapsed_alpha = (1.0 - openness * 2.2).clamp(0.0, 1.0);
    let expanded_alpha = ((openness - 0.45) / 0.55).clamp(0.0, 1.0);

    if collapsed_alpha > 0.01 {
        draw_collapsed(ui, panel, collapsed_alpha, app);
    }
    if expanded_alpha > 0.01 {
        return draw_expanded(ui, panel, expanded_alpha, app);
    }
    None
}

fn fade(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * a) as u8)
}

fn clock_text(config: &crate::config::Config) -> String {
    let fmt = match (config.clock_24h, config.show_seconds) {
        (true, false) => "%H:%M",
        (true, true) => "%H:%M:%S",
        (false, false) => "%l:%M %p",
        (false, true) => "%l:%M:%S %p",
    };
    chrono::Local::now().format(fmt).to_string().trim().to_string()
}

fn date_text() -> String {
    chrono::Local::now().format("%a %e %B").to_string()
}

// ---------------------------------------------------------------------------
// Collapsed
// ---------------------------------------------------------------------------

fn draw_collapsed(ui: &Ui, panel: Rect, alpha: f32, app: &NotchApp) {
    let painter = ui.painter_at(panel);
    let playing = app.snapshot().playing;

    // Centred clock, with a small accent dot to the left when something is playing —
    // enough to say "there is media here" without being a second thing to read.
    painter.text(
        panel.center(),
        Align2::CENTER_CENTER,
        clock_text(app.config()),
        FontId::proportional(14.0),
        fade(TEXT, alpha),
    );

    if playing {
        let dot = panel.center() - Vec2::new(34.0, 0.0);
        painter.circle_filled(dot, 3.0, fade(ACCENT, alpha));
    }

    // Timer on the left of the pill while it is running or paused mid-phase.
    let timer = app.timer();
    if app.config().show_timer && timer.is_active() && panel.width() >= 140.0 {
        let secs = timer.display_secs(&app.durations()) as u64;
        painter.text(
            egui::pos2(panel.left() + 10.0, panel.center().y),
            Align2::LEFT_CENTER,
            mmss(secs),
            FontId::proportional(10.0),
            fade(if timer.running { TEXT_DIM } else { TEXT_FAINT }, alpha),
        );
    }

    // An in-use device shows on the collapsed pill too. The whole point of the
    // indicator is to be seen without being looked for, so hiding it behind a hover
    // would defeat it.
    let privacy = app.system_state().privacy;
    if privacy.any() {
        let colour = if privacy.camera { LIVE_CAMERA } else { LIVE_MIC };
        painter.circle_filled(panel.center() + Vec2::new(34.0, 0.0), 3.0, fade(colour, alpha));
    }

    // Battery on the right of the pill, but only on a pill wide enough that it cannot
    // collide with the clock.
    let battery = app.system_state().battery;
    if panel.width() >= 140.0 {
        if let Some(label) = battery.label() {
            let colour = if battery.is_low() { WARN } else { TEXT_DIM };
            painter.text(
                egui::pos2(panel.right() - 10.0, panel.center().y),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(10.0),
                fade(colour, alpha),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Expanded
// ---------------------------------------------------------------------------

fn draw_expanded(ui: &mut Ui, panel: Rect, alpha: f32, app: &mut NotchApp) -> Action {
    let pad = 18.0;
    let inner = Rect::from_min_max(
        panel.min + Vec2::new(pad, pad * 0.75),
        panel.max - Vec2::new(pad, pad * 0.75),
    );

    let has_media = app.snapshot().track.is_some();
    let mut action: Action = None;

    // A header band across the top, holding the timer on the left and the system
    // readouts on the right. It only costs height when the timer is on.
    let header_h = if app.config().show_timer { 20.0 } else { 0.0 };
    let header = Rect::from_min_max(inner.min, egui::pos2(inner.max.x, inner.min.y + header_h));

    // Pin, top right. Always available, so the panel can be held open while reading
    // lyrics without keeping the cursor inside it.
    let pin_rect = Rect::from_min_size(
        Vec2::new(inner.max.x - 20.0, inner.min.y - 2.0).to_pos2(),
        Vec2::splat(20.0),
    );
    let pin_resp = ui.interact(pin_rect, ui.scope_id().with("pin"), Sense::click());
    icons::pin(
        &ui.painter_at(panel),
        pin_rect,
        fade(if app.pinned() { ACCENT } else { TEXT_FAINT }, alpha),
        app.pinned(),
    );
    if pin_resp.clicked() {
        app.toggle_pin();
    }

    // The launcher, left of the view toggle. It has a hotkey, but a hotkey nobody has
    // been told about is not a way in, so it gets somewhere to click as well.
    if app.config().show_launcher {
        let rect = Rect::from_min_size(
            Vec2::new(inner.max.x - 68.0, inner.min.y - 2.0).to_pos2(),
            Vec2::splat(20.0),
        );
        let resp = ui.interact(rect, ui.scope_id().with("launcher"), Sense::click());
        let tone = fade(if resp.hovered() { TEXT } else { TEXT_FAINT }, alpha);
        icons::search(&ui.painter_at(panel), rect, tone);
        if resp.clicked() {
            app.open_launcher();
        }
    }

    // The view toggle sits immediately left of the pin.
    if app.config().clipboard_history {
        let view_rect = Rect::from_min_size(
            Vec2::new(inner.max.x - 44.0, inner.min.y - 2.0).to_pos2(),
            Vec2::splat(20.0),
        );
        let view_resp = ui.interact(view_rect, ui.scope_id().with("view"), Sense::click());
        let painter = ui.painter_at(panel);
        let tone = fade(if view_resp.hovered() { TEXT } else { TEXT_FAINT }, alpha);
        match app.view() {
            // The icon shows where the toggle goes, not where it is.
            PanelView::Media => icons::list(&painter, view_rect, tone),
            PanelView::Clipboard => icons::note(&painter, view_rect, tone),
        }
        if view_resp.clicked() {
            app.toggle_view();
        }
    }

    draw_status(ui, panel, inner, alpha, app);
    if header_h > 0.0 {
        draw_timer(ui, panel, header, alpha, app);
    }

    // Everything below the header.
    let inner = Rect::from_min_max(egui::pos2(inner.min.x, inner.min.y + header_h), inner.max);

    if app.view() == PanelView::Clipboard {
        draw_clipboard(ui, panel, inner, alpha, app);
        return action;
    }

    if !has_media {
        draw_clock_face(ui, inner, alpha, app.config(), app.system_state().load);
        return action;
    }

    let snap = app.snapshot().clone();
    let track = snap.track.clone().unwrap_or_default();

    // Album art on the left, with the text block shifted clear of it.
    let art_size = (inner.height() * 0.46).min(76.0);
    let art_texture =
        if app.config().show_album_art { app.art_texture(&ui.ctx().clone()) } else { None };
    let text_x = match art_texture {
        Some(texture) => {
            let rect = Rect::from_min_size(inner.min, Vec2::splat(art_size));
            draw_art(ui, panel, rect, alpha, texture);
            inner.min.x + art_size + 12.0
        }
        None => inner.min.x,
    };
    let inner = Rect::from_min_max(Vec2::new(text_x, inner.min.y).to_pos2(), inner.max);

    let painter = ui.painter_at(panel);

    // Title and artist.
    painter.text(
        inner.min + Vec2::new(0.0, 0.0),
        Align2::LEFT_TOP,
        ellipsize(&track.title, 42),
        FontId::proportional(15.0),
        fade(TEXT, alpha),
    );
    painter.text(
        inner.min + Vec2::new(0.0, 20.0),
        Align2::LEFT_TOP,
        ellipsize(&track.artist, 48),
        FontId::proportional(12.0),
        fade(TEXT_DIM, alpha),
    );

    // Lyrics in the middle, which doubles as the swipe target: it is the largest piece
    // of the panel with nothing clickable in it.
    let lyric_rect = Rect::from_min_max(
        inner.min + Vec2::new(0.0, 44.0),
        Vec2::new(inner.max.x, inner.max.y - 44.0).to_pos2(),
    );
    let swipe = ui.interact(lyric_rect, ui.scope_id().with("swipe"), Sense::drag());
    if swipe.dragged() {
        app.add_drag(swipe.drag_delta().x);
    }
    if swipe.drag_stopped() {
        if let Some(cmd) = app.take_swipe() {
            action = Some(cmd);
        }
    }
    draw_lyrics(ui, panel, lyric_rect, alpha, app, snap.position_now_ms());

    // Progress and controls along the bottom.
    let bar_y = inner.max.y - 30.0;
    if let Some(cmd) = draw_progress(ui, panel, inner, bar_y, alpha, &snap) {
        action = Some(cmd);
    }

    let controls_y = inner.max.y - 12.0;
    if let Some(cmd) = draw_controls(ui, panel, inner, controls_y, alpha, &snap) {
        action = Some(cmd);
    }

    action
}

/// The clipboard history: one line per entry, newest first, click to put it back.
///
/// The number of rows comes from the space available rather than a fixed count, so a
/// taller panel shows more rather than leaving a gap.
fn draw_clipboard(ui: &mut Ui, clip: Rect, inner: Rect, alpha: f32, app: &mut NotchApp) {
    const ROW: f32 = 19.0;
    const FOOTER: f32 = 16.0;

    let list = Rect::from_min_max(
        inner.min + Vec2::new(0.0, 2.0),
        egui::pos2(inner.max.x, inner.max.y - FOOTER),
    );
    let rows = ((list.height() / ROW).floor() as usize).max(1);
    let previews = app.clipboard_previews(rows);

    let painter = ui.painter_at(clip);

    if previews.is_empty() {
        painter.text(
            list.center(),
            Align2::CENTER_CENTER,
            "Nothing copied yet",
            FontId::proportional(12.0),
            fade(TEXT_FAINT, alpha),
        );
        return;
    }

    let mut clicked: Option<usize> = None;
    for (i, preview) in previews.iter().enumerate() {
        let row = Rect::from_min_size(
            egui::pos2(list.min.x, list.min.y + i as f32 * ROW),
            Vec2::new(list.width(), ROW),
        );
        let resp = ui.interact(row, ui.scope_id().with(("clip", i)), Sense::click());
        if resp.hovered() {
            painter.rect_filled(
                row.shrink2(Vec2::new(0.0, 1.0)),
                CornerRadius::same(4),
                fade(Color32::from_rgb(0x2A, 0x2A, 0x33), alpha * 0.8),
            );
        }
        painter.text(
            egui::pos2(row.min.x + 6.0, row.center().y),
            Align2::LEFT_CENTER,
            ellipsize(preview, 58),
            FontId::proportional(12.0),
            fade(if resp.hovered() { TEXT } else { TEXT_DIM }, alpha),
        );
        if resp.clicked() {
            clicked = Some(i);
        }
    }

    if let Some(index) = clicked {
        app.copy_entry(index);
    }

    // Footer: the count on the left, a clear button on the right, replaced briefly by
    // the confirmation after an entry goes back on the clipboard.
    let count = app.clipboard_count();
    painter.text(
        egui::pos2(inner.min.x + 6.0, inner.max.y),
        Align2::LEFT_BOTTOM,
        format!("{count} kept"),
        FontId::proportional(10.0),
        fade(TEXT_FAINT, alpha),
    );

    if app.just_copied() {
        painter.text(
            egui::pos2(inner.max.x, inner.max.y),
            Align2::RIGHT_BOTTOM,
            "Copied",
            FontId::proportional(11.0),
            fade(ACCENT, alpha),
        );
    } else {
        let clear_rect =
            Rect::from_min_max(egui::pos2(inner.max.x - 44.0, inner.max.y - FOOTER), inner.max);
        let clear_resp = ui.interact(clear_rect, ui.scope_id().with("clipclear"), Sense::click());
        ui.painter_at(clip).text(
            egui::pos2(inner.max.x, inner.max.y),
            Align2::RIGHT_BOTTOM,
            "Clear",
            FontId::proportional(10.0),
            fade(if clear_resp.hovered() { TEXT } else { TEXT_FAINT }, alpha),
        );
        if clear_resp.clicked() {
            app.clipboard_clear();
        }
    }
}

/// The Pomodoro ring and clock, top left of the expanded panel.
///
/// Click to start or pause, secondary-click to reset. Two bindings on one small target
/// rather than a row of buttons: there is no room for a row of buttons, and the panel is
/// already dense.
fn draw_timer(ui: &mut Ui, clip: Rect, header: Rect, alpha: f32, app: &mut NotchApp) {
    let durations = app.durations();
    let timer = *app.timer();

    let radius = 7.0;
    let centre = egui::pos2(header.min.x + radius, header.center().y);
    let hit = Rect::from_min_size(header.min, Vec2::new(96.0, header.height().max(16.0)));
    let resp = ui.interact(hit, ui.scope_id().with("timer"), Sense::click());

    let painter = ui.painter_at(clip);
    let idle = !timer.is_active();
    let ring = if idle {
        TEXT_FAINT
    } else if timer.phase.is_break() {
        ACCENT
    } else {
        TEXT
    };

    painter.circle_stroke(centre, radius, Stroke::new(1.5, fade(TEXT_FAINT, alpha * 0.7)));
    let progress = timer.progress(&durations);
    if progress > 0.0 {
        draw_arc(&painter, centre, radius, progress, fade(ring, alpha));
    }
    // A paused timer gets a hollow ring; a running one gets a filled centre, so the
    // state reads without having to watch the digits change.
    if timer.running {
        painter.circle_filled(centre, 2.0, fade(ring, alpha));
    }

    let label = if idle {
        "Focus".to_string()
    } else {
        format!("{}  {}", mmss(timer.display_secs(&durations) as u64), timer.phase.label())
    };
    painter.text(
        egui::pos2(centre.x + radius + 6.0, centre.y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.0),
        fade(if idle { TEXT_FAINT } else { TEXT_DIM }, alpha),
    );

    if resp.clicked() {
        app.timer_toggle();
    }
    if resp.secondary_clicked() {
        app.timer_secondary();
    }
}

/// A stroked arc from twelve o'clock, clockwise, covering `fraction` of the circle.
///
/// egui has no arc primitive, so this is a polyline. The segment count scales with the
/// swept angle, which keeps a nearly-full ring from looking like a polygon without
/// spending points on a sliver.
fn draw_arc(
    painter: &egui::Painter,
    centre: egui::Pos2,
    radius: f32,
    fraction: f32,
    colour: Color32,
) {
    let sweep = fraction.clamp(0.0, 1.0) * std::f32::consts::TAU;
    let steps = ((sweep / 0.25).ceil() as usize).max(2);
    let points: Vec<egui::Pos2> = (0..=steps)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + sweep * (i as f32 / steps as f32);
            egui::pos2(centre.x + radius * a.cos(), centre.y + radius * a.sin())
        })
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(1.8, colour)));
}

/// Battery, network and, briefly after a scroll, volume. Drawn along the top of the
/// panel to the left of the pin, where there is nothing else competing for the space.
fn draw_status(ui: &Ui, clip: Rect, inner: Rect, alpha: f32, app: &NotchApp) {
    let painter = ui.painter_at(clip);
    let state = app.system_state();
    let mut x = inner.max.x - 26.0;
    let y = inner.min.y + 7.0;

    // In-use indicators first, so they sit closest to the middle of the panel where
    // the eye already is, rather than being crowded out at the edge by a long SSID.
    if state.privacy.any() {
        let (colour, label) = match (state.privacy.camera, state.privacy.microphone) {
            (true, true) => (LIVE_CAMERA, "Camera and mic"),
            (true, false) => (LIVE_CAMERA, "Camera"),
            _ => (LIVE_MIC, "Mic"),
        };
        let galley = painter.text(
            egui::pos2(x, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(11.0),
            fade(colour, alpha),
        );
        x -= galley.width() + 8.0;
        painter.circle_filled(egui::pos2(x, y), 3.0, fade(colour, alpha));
        x -= 12.0;
    }

    if let Some(label) = state.battery.label() {
        let colour = if state.battery.is_low() { WARN } else { TEXT_DIM };
        let galley = painter.text(
            egui::pos2(x, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(11.0),
            fade(colour, alpha),
        );
        x -= galley.width() + 10.0;
    }

    let net = &state.network;
    if net.kind != crate::system::NetworkKind::None {
        // Dim when there is a link but no route out, which is what a captive portal
        // looks like from here.
        let colour = if net.online { TEXT_DIM } else { WARN };
        let label = ellipsize(&net.short_label(), 18);
        let galley = painter.text(
            egui::pos2(x, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(11.0),
            fade(colour, alpha),
        );
        x -= galley.width() + 6.0;

        if let Some(bars) = net.bars {
            draw_signal_bars(&painter, egui::pos2(x, y), bars, alpha, colour);
            x -= 18.0;
        }
    }

    if app.volume_visible() {
        let width = 54.0;
        let bar = Rect::from_min_size(egui::pos2(x - width, y - 2.0), Vec2::new(width, 4.0));
        painter.rect_filled(bar, CornerRadius::same(2), fade(TEXT_FAINT, alpha * 0.6));
        let level = if state.volume.muted { 0.0 } else { state.volume.level.clamp(0.0, 1.0) };
        if level > 0.0 {
            let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * level, bar.height()));
            painter.rect_filled(filled, CornerRadius::same(2), fade(ACCENT, alpha));
        }
    }
}

/// Five ascending bars, the filled ones in `colour`.
fn draw_signal_bars(
    painter: &egui::Painter,
    right_centre: egui::Pos2,
    bars: u8,
    alpha: f32,
    colour: Color32,
) {
    const COUNT: u8 = 5;
    let width = 2.0;
    let gap = 1.5;
    for i in 0..COUNT {
        let h = 2.0 + f32::from(i) * 1.6;
        let x = right_centre.x - f32::from(COUNT - i) * (width + gap);
        let rect =
            Rect::from_min_size(egui::pos2(x, right_centre.y + 4.0 - h), Vec2::new(width, h));
        let lit = i < bars.min(COUNT);
        let c = if lit { colour } else { TEXT_FAINT };
        painter.rect_filled(
            rect,
            CornerRadius::same(1),
            fade(c, if lit { alpha } else { alpha * 0.5 }),
        );
    }
}

fn draw_clock_face(
    ui: &Ui,
    inner: Rect,
    alpha: f32,
    config: &crate::config::Config,
    load: crate::system::Load,
) {
    let painter = ui.painter_at(inner);
    painter.text(
        inner.center() - Vec2::new(0.0, 12.0),
        Align2::CENTER_CENTER,
        clock_text(config),
        FontId::proportional(44.0),
        fade(TEXT, alpha),
    );
    painter.text(
        inner.center() + Vec2::new(0.0, 22.0),
        Align2::CENTER_CENTER,
        date_text().trim().to_string(),
        FontId::proportional(13.0),
        fade(TEXT_DIM, alpha),
    );
    // The idle face is the one place with room to spare, so the machine's load goes
    // here rather than competing for the header with the battery and the network.
    painter.text(
        inner.center() + Vec2::new(0.0, 42.0),
        Align2::CENTER_CENTER,
        load_text(load),
        FontId::proportional(11.0),
        fade(TEXT_FAINT, alpha),
    );
}

/// Processor and memory load as one short line.
fn load_text(load: crate::system::Load) -> String {
    let pct = |v: f32| (v.clamp(0.0, 1.0) * 100.0).round() as u32;
    format!("CPU {}%     Memory {}%", pct(load.cpu), pct(load.memory))
}

fn draw_lyrics(ui: &Ui, clip: Rect, rect: Rect, alpha: f32, app: &NotchApp, position_ms: u64) {
    let painter = ui.painter_at(clip);
    let centre = rect.center();

    let message = |text: &str, c: Color32| {
        painter.text(
            centre,
            Align2::CENTER_CENTER,
            text.to_string(),
            FontId::proportional(13.0),
            fade(c, alpha),
        );
    };

    match app.lyrics_state() {
        LyricsState::Loading => message("Looking for lyrics…", TEXT_FAINT),
        LyricsState::Failed => message("Couldn't reach LRCLIB", TEXT_FAINT),
        LyricsState::None => message("No synced lyrics", TEXT_FAINT),
        LyricsState::Ready(lines) => {
            let i = index_at(lines, position_ms);
            // Three lines: the one playing, lit, with its neighbours dimmed. More than
            // that and the panel reads as a wall of text at a glance.
            let line_h = 22.0;
            for (offset, dim) in [(-1i32, TEXT_FAINT), (0, TEXT), (1, TEXT_DIM)] {
                let idx = i as i32 + offset;
                if idx < 0 || idx as usize >= lines.len() {
                    continue;
                }
                let size = if offset == 0 { 15.0 } else { 12.5 };
                painter.text(
                    centre + Vec2::new(0.0, offset as f32 * line_h),
                    Align2::CENTER_CENTER,
                    ellipsize(&lines[idx as usize].text, 52),
                    FontId::proportional(size),
                    fade(dim, alpha),
                );
            }
        }
    }
}

fn draw_progress(
    ui: &mut Ui,
    clip: Rect,
    inner: Rect,
    y: f32,
    alpha: f32,
    snap: &crate::media::Snapshot,
) -> Option<Command> {
    let duration_for_seek = snap.track.as_ref().map(|t| t.duration_secs).unwrap_or(0);

    // The clickable strip is taller than the drawn bar: a 3px target is unusable, and
    // the surrounding space is empty anyway.
    let hit = Rect::from_min_size(
        Vec2::new(inner.min.x, y - 7.0).to_pos2(),
        Vec2::new(inner.width(), 17.0),
    );
    let resp = ui.interact(hit, ui.scope_id().with("seek"), Sense::click_and_drag());

    let painter = ui.painter_at(clip);
    let duration = snap.track.as_ref().map(|t| t.duration_secs).unwrap_or(0);
    let frac = if duration > 0 {
        (snap.position_now_ms() as f32 / (duration as f32 * 1000.0)).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let track_rect =
        Rect::from_min_size(Vec2::new(inner.min.x, y).to_pos2(), Vec2::new(inner.width(), 3.0));
    painter.rect_filled(
        track_rect,
        CornerRadius::same(2),
        fade(Color32::from_rgba_unmultiplied(255, 255, 255, 36), alpha),
    );
    if frac > 0.0 {
        let filled = Rect::from_min_size(track_rect.min, Vec2::new(track_rect.width() * frac, 3.0));
        painter.rect_filled(filled, CornerRadius::same(2), fade(ACCENT, alpha));
    }

    // Elapsed and total, under the ends of the bar.
    painter.text(
        Vec2::new(inner.min.x, y + 6.0).to_pos2(),
        Align2::LEFT_TOP,
        mmss(snap.position_now_ms() / 1000),
        FontId::proportional(10.0),
        fade(TEXT_FAINT, alpha),
    );
    if duration > 0 {
        painter.text(
            Vec2::new(inner.max.x, y + 6.0).to_pos2(),
            Align2::RIGHT_TOP,
            mmss(duration),
            FontId::proportional(10.0),
            fade(TEXT_FAINT, alpha),
        );
    }

    // Seek on release rather than continuously: every drag frame would otherwise send a
    // request the player has to service.
    if resp.drag_stopped() || resp.clicked() {
        let pos = resp.interact_pointer_pos()?;
        let fraction = (pos.x - track_rect.min.x) / track_rect.width().max(1.0);
        return crate::media::seek_target_ms(fraction, duration_for_seek).map(Command::SeekTo);
    }
    None
}

fn draw_controls(
    ui: &mut Ui,
    clip: Rect,
    inner: Rect,
    y: f32,
    alpha: f32,
    snap: &crate::media::Snapshot,
) -> Option<Command> {
    let size = Vec2::splat(26.0);
    let gap = 12.0;
    let centre_x = inner.center().x;

    let slots = [
        (centre_x - size.x - gap, Command::Previous, snap.can_prev),
        (centre_x, Command::TogglePlayPause, true),
        (centre_x + size.x + gap, Command::Next, snap.can_next),
    ];

    let mut clicked = None;
    for (x, cmd, enabled) in slots {
        let rect = Rect::from_center_size(Vec2::new(x, y).to_pos2(), size);
        let resp: Response =
            ui.interact(rect, ui.scope_id().with(("ctl", x as i32)), Sense::click());

        let base = if !enabled {
            TEXT_FAINT
        } else if resp.hovered() {
            ACCENT
        } else {
            TEXT
        };
        let color = fade(base, alpha);
        let painter = ui.painter_at(clip);

        match cmd {
            Command::Previous => icons::previous(&painter, rect, color),
            Command::Next => icons::next(&painter, rect, color),
            Command::TogglePlayPause => {
                if snap.playing {
                    icons::pause(&painter, rect, color)
                } else {
                    icons::play(&painter, rect, color)
                }
            }
            // Not a button; seeking is driven by the progress bar.
            Command::SeekTo(_) => {}
        }

        if enabled && resp.clicked() {
            clicked = Some(cmd);
        }
    }
    clicked
}

/// Blends the art's accent into the panel's dark base.
///
/// Kept separate because it is the one part of the tint that has to behave for every
/// sleeve, pale ones included, and it is cheap to reason about in isolation.
fn tint_base(app: &NotchApp) -> [u8; 3] {
    const DARK: [u8; 3] = [12, 12, 16];
    if !app.config().tint_from_art {
        return DARK;
    }
    let Some(art) = app.snapshot().art.as_ref() else {
        return DARK;
    };
    crate::media::art::blend(DARK, art.accent, 0.22)
}

/// Draws an already-uploaded cover.
fn draw_art(ui: &Ui, clip: Rect, rect: Rect, alpha: f32, texture: TextureId) {
    let painter = ui.painter_at(clip);
    painter.image(
        texture,
        rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::from_white_alpha((255.0 * alpha) as u8),
    );
}
