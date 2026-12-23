//! The launcher window.
//!
//! A focusable viewport of its own rather than a view inside the notch: the overlay
//! carries `WS_EX_NOACTIVATE` so that clicking it never steals focus from what you were
//! typing in, and a window that cannot take focus cannot take keystrokes either. A
//! search box has to be its own window.

use std::sync::{Arc, Mutex};

use egui::{Align2, Color32, Context, CornerRadius, FontId, Key, RichText, ViewportBuilder};
use egui::{ViewportClass, ViewportId};

use super::win::{launch, Index};
use super::{rank, Entry, MAX_RESULTS};

const WIDTH: f32 = 520.0;
/// The box alone; the window grows as results appear.
const ROW_H: f32 = 34.0;
const INPUT_H: f32 = 64.0;

struct State {
    query: String,
    /// Which row Enter would start, moved with the arrow keys.
    selected: usize,
    index: Index,
    /// Cleared when the window closes, so the next open starts empty rather than on
    /// whatever was typed an hour ago.
    open: bool,
}

pub struct Launcher {
    state: Arc<Mutex<State>>,
}

impl Launcher {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                query: String::new(),
                selected: 0,
                index: Index::spawn(),
                open: false,
            })),
        }
    }

    /// Opens the launcher, resetting whatever was typed last time.
    pub fn begin(&mut self) {
        if let Ok(mut state) = self.state.lock() {
            state.query.clear();
            state.selected = 0;
            state.open = !state.open;
        }
    }

    /// Shows the window while it is open. Call every frame.
    pub fn show(&mut self, ctx: &Context) {
        let is_open = self.state.lock().map(|s| s.open).unwrap_or(false);
        if !is_open {
            return;
        }

        let rows = self
            .state
            .lock()
            .map(|s| rank(&s.index.entries(), &s.query, MAX_RESULTS).len())
            .unwrap_or(0);
        let height = INPUT_H + rows as f32 * ROW_H + if rows > 0 { 8.0 } else { 0.0 };

        // Centred horizontally and set high rather than in the middle: a list grows
        // downwards, and a window centred on its empty state walks up the screen as
        // results arrive.
        let screen = crate::platform::primary_work_area();
        let scale = ctx.pixels_per_point().max(0.5);
        let x = screen.x as f32 / scale + (screen.w as f32 / scale - WIDTH) * 0.5;
        let y = screen.y as f32 / scale + (screen.h as f32 / scale) * 0.22;

        let builder = ViewportBuilder::default()
            .with_title("Notchify Launcher")
            .with_inner_size([WIDTH, height])
            .with_position([x, y])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top()
            .with_taskbar(false);

        let state = Arc::clone(&self.state);
        ctx.show_viewport_deferred(
            ViewportId::from_hash_of("notchify-launcher"),
            builder,
            move |ui, class| {
                if class == ViewportClass::EmbeddedWindow {
                    if let Ok(mut state) = state.lock() {
                        state.open = false;
                    }
                    return;
                }
                if let Ok(mut state) = state.lock() {
                    body(ui, &mut state);
                }
            },
        );
    }
}

fn body(ui: &mut egui::Ui, state: &mut State) {
    let entries = state.index.entries();
    let results: Vec<Entry> =
        rank(&entries, &state.query, MAX_RESULTS).into_iter().cloned().collect();

    // Escape always closes, whatever has focus.
    if ui.input(|i| i.key_pressed(Key::Escape) || i.viewport().close_requested()) {
        state.open = false;
        return;
    }

    // Arrow keys move the selection; Enter starts it. Read before the text box so the
    // box does not swallow them.
    let (up, down, enter) = ui.input(|i| {
        (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter))
    });
    if down && !results.is_empty() {
        state.selected = (state.selected + 1).min(results.len() - 1);
    }
    if up {
        state.selected = state.selected.saturating_sub(1);
    }
    state.selected = state.selected.min(results.len().saturating_sub(1));

    egui::CentralPanel::no_frame().show(ui, |ui| {
        let full = ui.max_rect();
        ui.painter().rect_filled(
            full,
            CornerRadius::same(14),
            Color32::from_rgba_unmultiplied(0x16, 0x16, 0x1A, 0xF2),
        );

        // The viewport inherits egui's default light styling, which makes the search
        // box white on a dark window. Scoped to this Ui so the settings window keeps
        // the ordinary look.
        {
            let visuals = ui.visuals_mut();
            visuals.extreme_bg_color = Color32::from_rgb(0x22, 0x22, 0x29);
            visuals.override_text_color = Some(Color32::from_gray(0xEE));
            visuals.selection.bg_fill = Color32::from_rgb(0x7A, 0xA2, 0xF7).gamma_multiply(0.5);
            visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
        }

        ui.add_space(18.0);
        let box_response = ui.add_sized(
            [WIDTH - 32.0, 32.0],
            egui::TextEdit::singleline(&mut state.query)
                .hint_text("Search applications")
                .font(FontId::proportional(16.0))
                .margin(egui::Margin::symmetric(10, 6)),
        );
        // The window exists to be typed into, so the caret goes in it on every frame
        // it is open rather than waiting for a click.
        box_response.request_focus();

        if box_response.changed() {
            state.selected = 0;
        }

        if results.is_empty() {
            ui.add_space(6.0);
            let message = if state.query.trim().is_empty() && !state.index.ready() {
                "Reading the Start Menu…"
            } else if state.query.trim().is_empty() {
                "Start typing"
            } else {
                "No match"
            };
            ui.label(RichText::new(message).size(12.0).color(Color32::from_gray(0x70)));
            return;
        }

        ui.add_space(4.0);
        for (row, entry) in results.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(WIDTH - 20.0, ROW_H - 4.0), egui::Sense::click());
            let chosen = row == state.selected;
            if chosen || response.hovered() {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(8),
                    Color32::from_rgba_unmultiplied(
                        0x7A,
                        0xA2,
                        0xF7,
                        if chosen { 0x40 } else { 0x20 },
                    ),
                );
            }
            ui.painter().text(
                rect.left_center() + egui::vec2(12.0, 0.0),
                Align2::LEFT_CENTER,
                &entry.name,
                FontId::proportional(14.0),
                Color32::from_gray(0xF0),
            );
            if response.clicked() {
                launch(&entry.path);
                state.open = false;
                return;
            }
        }

        if enter {
            if let Some(entry) = results.get(state.selected) {
                launch(&entry.path);
            }
            state.open = false;
        }
    });
}
