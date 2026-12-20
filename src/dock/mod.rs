//! The dock: grouping running windows, and the magnifying layout.
//!
//! Both halves here are portable and tested. The layout in particular is worth testing
//! rather than eyeballing: icons grow under the cursor *and push their neighbours
//! apart*, so a mistake does not look like a wrong number, it looks like icons
//! overlapping or the row drifting off centre as the cursor moves.

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use win::DockBridge;

#[cfg(windows)]
mod view;

#[cfg(windows)]
pub use view::Dock;

#[cfg(not(windows))]
mod stub;

#[cfg(not(windows))]
pub use stub::DockBridge;

/// A decoded application icon, ready to upload as a texture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub width: u32,
    pub height: u32,
    /// Straight RGBA, not premultiplied.
    pub rgba: Vec<u8>,
}

/// A top-level window worth showing in the dock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockWindow {
    pub hwnd: isize,
    pub title: String,
    /// Full path to the owning process's image, as the system reports it.
    pub exe_path: String,
}

impl DockWindow {
    /// The file name, lowercased, which is what groups windows together.
    pub fn exe_name(&self) -> String {
        self.exe_path.rsplit(['\\', '/']).next().unwrap_or(&self.exe_path).to_ascii_lowercase()
    }
}

/// One dock icon: an application, with every window it has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockItem {
    pub exe_name: String,
    pub exe_path: String,
    /// What to show in the tooltip: the title when there is one window, the application
    /// name and a count when there are several.
    pub label: String,
    pub hwnds: Vec<isize>,
}

/// Groups windows by the process that owns them, preserving first-seen order.
///
/// Z-order is the order `EnumWindows` reports, so first-seen means most recently used,
/// which is a more useful dock order than anything alphabetical.
pub fn group(windows: &[DockWindow]) -> Vec<DockItem> {
    let mut items: Vec<DockItem> = Vec::new();

    for window in windows {
        let name = window.exe_name();
        if name.is_empty() {
            continue;
        }
        match items.iter_mut().find(|i| i.exe_name == name) {
            Some(item) => item.hwnds.push(window.hwnd),
            None => items.push(DockItem {
                exe_name: name,
                exe_path: window.exe_path.clone(),
                label: window.title.clone(),
                hwnds: vec![window.hwnd],
            }),
        }
    }

    for item in &mut items {
        if item.hwnds.len() > 1 {
            let app = friendly_name(&item.exe_name);
            item.label = format!("{app} ({} windows)", item.hwnds.len());
        } else if item.label.is_empty() {
            item.label = friendly_name(&item.exe_name);
        }
    }

    items
}

/// `chrome.exe` to `Chrome`. Crude on purpose: the alternative is reading the version
/// resource of every running executable on every refresh.
fn friendly_name(exe_name: &str) -> String {
    let stem = exe_name.strip_suffix(".exe").unwrap_or(exe_name);
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// How much an icon grows, given its distance from the cursor along the dock.
///
/// A raised cosine rather than a linear ramp: the first derivative is zero at both ends,
/// so an icon does not start growing with a visible jolt as the cursor crosses into
/// range, and the peak is flat enough that the icon under the cursor does not twitch as
/// the cursor moves within it.
pub fn magnification(distance: f32, radius: f32, max_extra: f32) -> f32 {
    if !distance.is_finite() || radius <= 0.0 || max_extra <= 0.0 {
        return 0.0;
    }
    let d = (distance.abs() / radius).clamp(0.0, 1.0);
    let falloff = 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
    max_extra * falloff
}

/// A laid-out icon: where its centre sits along the dock, and how big it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub centre: f32,
    pub size: f32,
}

/// Lays a row of icons out, centred on `centre_x`, growing the ones near `cursor_x`.
///
/// The two passes matter: sizes are decided from the *unmagnified* positions, then the
/// row is laid out from those sizes. Deciding each icon's size from where it ended up
/// after its neighbours grew would feed back on itself and the row would judder.
pub fn layout(
    count: usize,
    centre_x: f32,
    base: f32,
    gap: f32,
    cursor_x: Option<f32>,
    radius: f32,
    max_extra: f32,
) -> Vec<Slot> {
    if count == 0 {
        return Vec::new();
    }
    let base = base.max(1.0);
    let gap = gap.max(0.0);

    // Pass one: resting positions, and the size each icon takes from them.
    let resting_width = count as f32 * base + (count - 1) as f32 * gap;
    let resting_left = centre_x - resting_width * 0.5;
    let sizes: Vec<f32> = (0..count)
        .map(|i| {
            let resting_centre = resting_left + i as f32 * (base + gap) + base * 0.5;
            match cursor_x {
                Some(cx) => base + magnification(resting_centre - cx, radius, max_extra),
                None => base,
            }
        })
        .collect();

    // Pass two: pack the sized icons, still centred on the same point, so the row grows
    // outwards from the middle rather than sliding sideways.
    let total: f32 = sizes.iter().sum::<f32>() + (count - 1) as f32 * gap;
    let mut x = centre_x - total * 0.5;
    sizes
        .into_iter()
        .map(|size| {
            let slot = Slot { centre: x + size * 0.5, size };
            x += size + gap;
            slot
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(hwnd: isize, title: &str, path: &str) -> DockWindow {
        DockWindow { hwnd, title: title.into(), exe_path: path.into() }
    }

    #[test]
    fn the_executable_name_is_the_file_name_lowercased() {
        let w = window(1, "x", "C:\\Program Files\\Thing\\Thing.EXE");
        assert_eq!(w.exe_name(), "thing.exe");
        // A bare name with no directory still works.
        assert_eq!(window(1, "x", "notepad.exe").exe_name(), "notepad.exe");
        assert_eq!(window(1, "x", "").exe_name(), "");
    }

    #[test]
    fn windows_of_one_process_become_one_icon() {
        let items = group(&[
            window(1, "Tab one", "C:\\x\\chrome.exe"),
            window(2, "Tab two", "C:\\x\\Chrome.exe"),
            window(3, "Notes", "C:\\y\\notepad.exe"),
        ]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].hwnds, vec![1, 2]);
        assert_eq!(items[1].hwnds, vec![3]);
    }

    #[test]
    fn first_seen_order_is_kept() {
        // EnumWindows reports in Z-order, so first seen is most recently used, which is
        // a more useful dock order than anything alphabetical.
        let items = group(&[
            window(1, "Notes", "C:\\y\\notepad.exe"),
            window(2, "Tab", "C:\\x\\chrome.exe"),
        ]);
        assert_eq!(items[0].exe_name, "notepad.exe");
        assert_eq!(items[1].exe_name, "chrome.exe");
    }

    #[test]
    fn a_single_window_is_labelled_by_its_title() {
        let items = group(&[window(1, "Tab one", "C:\\x\\chrome.exe")]);
        assert_eq!(items[0].label, "Tab one");
    }

    #[test]
    fn several_windows_are_labelled_by_application_and_count() {
        let items = group(&[
            window(1, "Tab one", "C:\\x\\chrome.exe"),
            window(2, "Tab two", "C:\\x\\chrome.exe"),
        ]);
        assert_eq!(items[0].label, "Chrome (2 windows)");
    }

    #[test]
    fn an_untitled_window_falls_back_to_the_application_name() {
        let items = group(&[window(1, "", "C:\\x\\chrome.exe")]);
        assert_eq!(items[0].label, "Chrome");
    }

    #[test]
    fn a_window_with_no_known_process_is_dropped() {
        let items = group(&[window(1, "Ghost", "")]);
        assert!(items.is_empty());
    }

    #[test]
    fn magnification_peaks_under_the_cursor_and_fades_to_nothing() {
        assert!((magnification(0.0, 100.0, 30.0) - 30.0).abs() < 1e-4);
        assert_eq!(magnification(100.0, 100.0, 30.0), 0.0);
        assert_eq!(magnification(500.0, 100.0, 30.0), 0.0, "beyond the radius is clamped");
        // Symmetric: which side of the cursor an icon is on cannot matter.
        assert_eq!(magnification(40.0, 100.0, 30.0), magnification(-40.0, 100.0, 30.0));
    }

    #[test]
    fn magnification_eases_in_rather_than_starting_with_a_jolt() {
        // The derivative is zero at the edge, so the growth just inside the radius is a
        // small fraction of the peak. A linear ramp would give 10% here.
        let edge = magnification(90.0, 100.0, 30.0);
        assert!(edge < 30.0 * 0.03, "edge growth was {edge}");
    }

    #[test]
    fn magnification_is_safe_at_degenerate_settings() {
        assert_eq!(magnification(0.0, 0.0, 30.0), 0.0);
        assert_eq!(magnification(0.0, 100.0, 0.0), 0.0);
        assert_eq!(magnification(f32::NAN, 100.0, 30.0), 0.0);
    }

    #[test]
    fn an_empty_dock_lays_out_to_nothing() {
        assert!(layout(0, 500.0, 48.0, 8.0, None, 120.0, 24.0).is_empty());
    }

    #[test]
    fn a_resting_row_is_centred_and_evenly_spaced() {
        let slots = layout(4, 500.0, 48.0, 8.0, None, 120.0, 24.0);
        assert_eq!(slots.len(), 4);
        for s in &slots {
            assert_eq!(s.size, 48.0);
        }
        // Centred: the midpoint of the first and last icons is the dock's centre.
        let mid = (slots[0].centre + slots[3].centre) * 0.5;
        assert!((mid - 500.0).abs() < 1e-3, "midpoint was {mid}");
        // Evenly spaced, with the gap between edges.
        let step = slots[1].centre - slots[0].centre;
        assert!((step - 56.0).abs() < 1e-3, "step was {step}");
    }

    #[test]
    fn hovering_grows_the_nearest_icon_most() {
        let resting = layout(5, 500.0, 48.0, 8.0, None, 120.0, 24.0);
        let hovered = layout(5, 500.0, 48.0, 8.0, Some(resting[0].centre), 120.0, 24.0);
        assert!(hovered[0].size > hovered[1].size);
        assert!(hovered[1].size > hovered[2].size);
        assert!((hovered[0].size - 72.0).abs() < 1e-3, "peak was {}", hovered[0].size);
    }

    #[test]
    fn the_row_stays_centred_and_ordered_however_it_grows() {
        let resting = layout(6, 500.0, 48.0, 8.0, None, 120.0, 24.0);
        for probe in [resting[0].centre, resting[2].centre, resting[5].centre, 500.0] {
            let slots = layout(6, 500.0, 48.0, 8.0, Some(probe), 120.0, 24.0);
            let span_start = slots[0].centre - slots[0].size * 0.5;
            let span_end = slots[5].centre + slots[5].size * 0.5;
            let mid = (span_start + span_end) * 0.5;
            assert!((mid - 500.0).abs() < 1e-3, "row drifted to {mid} for cursor {probe}");

            // No overlaps, and no reordering: adjacent icons keep a full gap between
            // their edges however much they grew.
            for pair in slots.windows(2) {
                let edge_gap =
                    (pair[1].centre - pair[1].size * 0.5) - (pair[0].centre + pair[0].size * 0.5);
                assert!((edge_gap - 8.0).abs() < 1e-3, "edge gap was {edge_gap}");
            }
        }
    }

    #[test]
    fn a_cursor_far_from_the_dock_leaves_it_at_rest() {
        let resting = layout(4, 500.0, 48.0, 8.0, None, 120.0, 24.0);
        let far = layout(4, 500.0, 48.0, 8.0, Some(5000.0), 120.0, 24.0);
        assert_eq!(resting, far);
    }
}
