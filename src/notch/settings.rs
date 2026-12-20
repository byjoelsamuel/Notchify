//! The settings window: a second viewport, opened from the tray.
//!
//! Deferred rather than immediate, because a deferred viewport keeps its own repaint
//! cadence. An immediate one would tie the settings window's frame rate to the notch's,
//! and the notch deliberately sits idle at two frames a second when nothing is moving.
//!
//! Everything it edits is already persisted by `config`, so this window is a view onto
//! that struct and nothing more: there is no separate settings state to keep in step.

use std::sync::{Arc, Mutex};

use egui::{Color32, Context, ViewportBuilder, ViewportClass, ViewportId};

use crate::config::{self, Config, MonitorChoice};

/// Shared with the viewport callback, which cannot borrow the app.
pub type Shared = Arc<Mutex<Config>>;

/// Bumped whenever the window is asked to close, so the app can drop the viewport.
pub struct Settings {
    pub shared: Shared,
    pub open: bool,
    /// The config as the window last left it, to notice edits without comparing every
    /// field by hand in the app.
    last_seen: Config,
}

impl Settings {
    pub fn new(config: &Config) -> Self {
        Self {
            shared: Arc::new(Mutex::new(config.clone())),
            open: false,
            last_seen: config.clone(),
        }
    }

    /// Opens the window, seeding it with the config in force right now.
    pub fn open_with(&mut self, config: &Config) {
        if let Ok(mut guard) = self.shared.lock() {
            *guard = config.clone();
        }
        self.last_seen = config.clone();
        self.open = true;
    }

    /// The edited config, if the window has changed anything since the last call.
    ///
    /// Returns the clamped value, so a width typed straight into the field cannot escape
    /// the range the loader would have enforced on the next start.
    pub fn take_change(&mut self) -> Option<Config> {
        let current = self.shared.lock().ok()?.clone();
        if current == self.last_seen {
            return None;
        }
        let clamped = current.clamped();
        self.last_seen = clamped.clone();
        // Write the clamped value back, so the window shows what was actually applied
        // rather than what was typed.
        if let Ok(mut guard) = self.shared.lock() {
            *guard = clamped.clone();
        }
        Some(clamped)
    }
}

pub fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("notchify-settings")
}

fn builder() -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title("Notchify settings")
        .with_inner_size([420.0, 560.0])
        .with_min_inner_size([360.0, 360.0])
        .with_resizable(true)
}

/// Shows the window. Returns false once the user has closed it.
pub fn show(ctx: &Context, shared: &Shared) -> bool {
    let shared = Arc::clone(shared);
    let still_open = Arc::new(Mutex::new(true));
    let closed_flag = Arc::clone(&still_open);

    // The callback is handed a `Ui` for the new viewport, not its `Context`.
    ctx.show_viewport_deferred(viewport_id(), builder(), move |ui, class| {
        if class == ViewportClass::EmbeddedWindow {
            // The backend would not give us a real window. Nothing useful to draw.
            if let Ok(mut open) = closed_flag.lock() {
                *open = false;
            }
            return;
        }

        egui::CentralPanel::default_margins().show(ui, |ui| {
            if let Ok(mut config) = shared.lock() {
                body(ui, &mut config);
            }
        });

        if ui.input(|i| i.viewport().close_requested()) {
            if let Ok(mut open) = closed_flag.lock() {
                *open = false;
            }
        }
    });

    still_open.lock().map(|g| *g).unwrap_or(false)
}

fn body(ui: &mut egui::Ui, config: &mut Config) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Clock");
        ui.checkbox(&mut config.clock_24h, "24-hour time");
        ui.checkbox(&mut config.show_seconds, "Show seconds");

        ui.add_space(12.0);
        ui.heading("Placement");
        ui.horizontal(|ui| {
            ui.label("Monitor");
            egui::ComboBox::from_id_salt("monitor")
                .selected_text(match config.monitor {
                    MonitorChoice::Primary => "Primary",
                    MonitorChoice::Cursor => "Follow the cursor",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut config.monitor, MonitorChoice::Primary, "Primary");
                    ui.selectable_value(
                        &mut config.monitor,
                        MonitorChoice::Cursor,
                        "Follow the cursor",
                    );
                });
        });
        ui.checkbox(&mut config.start_pinned, "Start held open");

        ui.add_space(12.0);
        ui.heading("Hotkeys");
        hotkey_row(ui, "Hold the panel open", true);
        hotkey_field(ui, &mut config.hotkey);
        hotkey_row(ui, "Capture text from the screen", false);
        hotkey_field(ui, &mut config.capture_hotkey);

        ui.add_space(12.0);
        ui.heading("Media");
        ui.checkbox(&mut config.show_lyrics, "Synced lyrics");
        ui.checkbox(&mut config.show_album_art, "Album art");
        ui.add_enabled(
            config.show_album_art,
            egui::Checkbox::new(&mut config.tint_from_art, "Tint the panel from the cover"),
        );

        ui.add_space(12.0);
        ui.heading("Dock");
        ui.checkbox(&mut config.show_dock, "Show the dock");
        ui.add_enabled_ui(config.show_dock, |ui| {
            size_row(ui, "Icon size", &mut config.dock_icon_size, (24.0, 96.0));
            size_row(ui, "Magnification", &mut config.dock_magnify, (0.0, 64.0));
            size_row(ui, "Spacing", &mut config.dock_gap, (0.0, 32.0));
            size_row(ui, "Magnifier reach", &mut config.dock_radius, (40.0, 400.0));
            ui.label(
                egui::RichText::new(
                    "Move the cursor to the bottom edge of the screen to show it. It sits \
                     above the taskbar, on the primary display.",
                )
                .weak(),
            );
        });

        ui.add_space(12.0);
        ui.heading("Clipboard");
        ui.checkbox(&mut config.clipboard_history, "Keep a clipboard history");
        ui.add_enabled_ui(config.clipboard_history, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut config.clipboard_entries, 1..=100));
                ui.label("Entries kept");
            });
            ui.label(
                egui::RichText::new("History lives in memory only and goes when Notchify closes.")
                    .weak(),
            );
        });

        ui.add_space(12.0);
        ui.heading("Timer");
        ui.checkbox(&mut config.show_timer, "Show the timer");
        ui.add_enabled_ui(config.show_timer, |ui| {
            ui.checkbox(&mut config.stopwatch, "Count up instead of a Pomodoro");
            ui.add_enabled_ui(!config.stopwatch, |ui| {
                minutes_row(ui, "Focus", &mut config.work_minutes, 60.0);
                minutes_row(ui, "Break", &mut config.break_minutes, 30.0);
                minutes_row(ui, "Long break", &mut config.long_break_minutes, 60.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut config.cycles_per_long_break, 1..=12));
                    ui.label("Focus blocks per long break");
                });
            });
            ui.label(
                egui::RichText::new(
                    "Click the ring to start or pause. Right-click to skip the phase, \
                     or to reset it when stopped.",
                )
                .weak(),
            );
        });

        ui.add_space(12.0);
        ui.heading("Size");
        ui.label(egui::RichText::new("In logical points, before display scaling.").weak());
        size_row(ui, "Collapsed width", &mut config.collapsed_width, config::COLLAPSED_W);
        size_row(ui, "Collapsed height", &mut config.collapsed_height, config::COLLAPSED_H);
        size_row(ui, "Expanded width", &mut config.expanded_width, config::EXPANDED_W);
        size_row(ui, "Expanded height", &mut config.expanded_height, config::EXPANDED_H);

        ui.add_space(12.0);
        ui.heading("Hover");
        size_row(ui, "Reach to open", &mut config.hover_slack, (0.0, 120.0));
        size_row(ui, "Slack before closing", &mut config.leave_slack, (0.0, 240.0));

        ui.add_space(12.0);
        ui.heading("Background");
        tint_row(ui, config);

        ui.add_space(16.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Reset to defaults").clicked() {
                // The pin is left alone: it is the one field the notch itself writes,
                // and resetting it out from under a held-open panel is surprising.
                let pinned = config.start_pinned;
                *config = Config::default();
                config.start_pinned = pinned;
            }
            ui.label(egui::RichText::new("Changes apply at once and are saved.").weak());
        });
    });
}

fn hotkey_row(ui: &mut egui::Ui, label: &str, first: bool) {
    if !first {
        ui.add_space(6.0);
    }
    ui.label(label);
}

/// A free-text hotkey field, validated as it is typed.
///
/// Text rather than a key capture: capturing a combination means swallowing input while
/// the field has focus, including the combinations the user needs to get out of it.
fn hotkey_field(ui: &mut egui::Ui, value: &mut String) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(value).desired_width(140.0));

        let trimmed = value.trim();
        if trimmed.is_empty() {
            ui.label(egui::RichText::new("Off").weak());
        } else if let Some(parsed) = crate::hotkey::parse(trimmed) {
            ui.label(egui::RichText::new(crate::hotkey::format(parsed)).weak());
        } else {
            ui.label(
                egui::RichText::new("Not a combination").color(Color32::from_rgb(0xE0, 0x7A, 0x5F)),
            );
        }
    });
}

fn minutes_row(ui: &mut egui::Ui, label: &str, value: &mut f32, max: f32) {
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(value, 1.0..=max).fixed_decimals(0).suffix(" min"));
        ui.label(label);
    });
}

fn size_row(ui: &mut egui::Ui, label: &str, value: &mut f32, range: (f32, f32)) {
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(value, range.0..=range.1).fixed_decimals(0));
        ui.label(label);
    });
}

fn tint_row(ui: &mut egui::Ui, config: &mut Config) {
    let [r, g, b, a] = config::tint_to_rgba(config.acrylic_tint);
    let mut colour = Color32::from_rgba_unmultiplied(r, g, b, a);

    ui.horizontal(|ui| {
        // OnlyBlend: the alpha here is the tint's own opacity over the blurred desktop,
        // so an additive picker would be the wrong model as well as the wrong preview.
        egui::widgets::color_picker::color_edit_button_srgba(
            ui,
            &mut colour,
            egui::widgets::color_picker::Alpha::OnlyBlend,
        );
        ui.label("Acrylic tint");
    });

    let next = config::tint_from_rgba(colour.to_srgba_unmultiplied());
    if next != config.acrylic_tint {
        config.acrylic_tint = next;
    }
}
