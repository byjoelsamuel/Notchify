// A release build must not open a console window behind the overlay. Debug builds keep
// one, because a panic in an invisible always-on-top window is otherwise silent.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod config;
mod lyrics;
mod media;
mod platform;
mod system;

mod notch;
#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() -> eframe::Result<()> {
    use egui::ViewportBuilder;

    // The window must be positioned before it is shown, or it appears centred and jumps
    // to the top edge on the first frame. Monitor size comes straight from Win32 since
    // there is no window yet to ask about.
    let config = config::Config::load();
    let expanded = config.expanded();

    let screen = platform::primary_screen();
    let scale = platform::system_scale();
    let logical_w = screen.w as f32 / scale;
    let x = ((logical_w - expanded.0) * 0.5).max(0.0);

    let viewport = ViewportBuilder::default()
        .with_title("Notchify")
        .with_inner_size([expanded.0, expanded.1])
        .with_min_inner_size([expanded.0, expanded.1])
        .with_position([x, 0.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        // No taskbar button: the notch is reached by looking at it, and it is closed
        // from the tray.
        .with_taskbar(false);

    let options = eframe::NativeOptions {
        viewport,
        // The overlay is composited over the desktop, so it must not paint a background
        // of its own anywhere the panel does not cover.
        ..Default::default()
    };

    eframe::run_native(
        "Notchify",
        options,
        Box::new(move |cc| Ok(Box::new(notch::NotchApp::new(cc, config)))),
    )
}

#[cfg(not(windows))]
fn main() {
    // Notchify is a Windows overlay; this build exists so the portable modules can be
    // compiled and tested on a Linux CI host.
    eprintln!("notchify {} is Windows-only", env!("CARGO_PKG_VERSION"));
}
