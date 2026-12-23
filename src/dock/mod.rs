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
        exe_name(&self.exe_path)
    }
}

/// The file name of a path, lowercased.
///
/// Identity for an application throughout the dock: a pinned entry and a running process
/// can be spelled differently — a shortcut, a different drive casing, a 32-bit path —
/// and matching on the whole path would give the same application two icons.
pub fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_ascii_lowercase()
}

/// One dock icon: an application, with every window it has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockItem {
    pub exe_name: String,
    pub exe_path: String,
    /// What to show in the tooltip: the title when there is one window, the application
    /// name and a count when there are several.
    pub label: String,
    /// Empty for a pinned application that is not running, which is the one case where
    /// a click has to start the application rather than raise a window.
    pub hwnds: Vec<isize>,
    pub pinned: bool,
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
                pinned: false,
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

/// Merges the pinned applications with what is actually running.
///
/// Pinned entries come first, in their stored order, and are always present: that is the
/// point of pinning, and a dock whose icons move as windows open and close is a dock
/// nobody can build muscle memory for. A pinned application that *is* running keeps its
/// windows, so it stays one icon rather than appearing twice. Everything else follows in
/// the Z-order `group` reported.
pub fn merge(pinned: &[String], running: Vec<DockItem>) -> Vec<DockItem> {
    let mut out: Vec<DockItem> = Vec::with_capacity(pinned.len() + running.len());
    let mut taken = vec![false; running.len()];

    for path in pinned {
        let name = exe_name(path);
        // A duplicate pin would otherwise give one application two icons, and the second
        // would never match a running window.
        if name.is_empty() || out.iter().any(|i| i.exe_name == name) {
            continue;
        }
        match running.iter().position(|i| i.exe_name == name) {
            Some(index) => {
                taken[index] = true;
                let mut item = running[index].clone();
                item.pinned = true;
                // The pinned path wins over the running one, so every pinned row is a
                // faithful copy of the stored list and a reorder can be read straight
                // back out of the row. A shortcut pinned by the user also stays the
                // thing that gets launched.
                item.exe_path = path.clone();
                out.push(item);
            }
            None => out.push(DockItem {
                exe_name: name.clone(),
                // The pinned path, not the running one: it is what starts the
                // application and what the icon is read from.
                exe_path: path.clone(),
                label: friendly_name(&name),
                hwnds: Vec::new(),
                pinned: true,
            }),
        }
    }

    for (index, item) in running.into_iter().enumerate() {
        if !taken[index] {
            out.push(item);
        }
    }

    out
}

/// Pins an application, or unpins it if it is already pinned. Returns whether it is now
/// pinned.
///
/// Matching is by executable name rather than path, so unpinning works even when the
/// running process reports a path that differs from the one that was pinned.
pub fn toggle_pin(pinned: &mut Vec<String>, exe_path: &str) -> bool {
    let name = exe_name(exe_path);
    if name.is_empty() {
        return false;
    }
    let before = pinned.len();
    pinned.retain(|p| exe_name(p) != name);
    if pinned.len() != before {
        return false;
    }
    pinned.push(exe_path.to_owned());
    true
}

/// Moves the pinned entry at `from` so that it sits at index `to`.
///
/// Out-of-range indices are clamped rather than rejected: `to` is derived from a cursor
/// position during a drag, so it runs past both ends of the row whenever the user drags
/// an icon off the end, which is how one asks for "first" and "last".
pub fn reorder(pinned: &mut Vec<String>, from: usize, to: usize) {
    if from >= pinned.len() || from == to {
        return;
    }
    let entry = pinned.remove(from);
    let to = to.min(pinned.len());
    pinned.insert(to, entry);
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
    fn pinned_applications_lead_the_row_in_their_stored_order() {
        let running = group(&[window(1, "Notes", "C:\\y\\notepad.exe")]);
        let items = merge(&["C:\\x\\code.exe".into(), "C:\\x\\chrome.exe".into()], running);
        let names: Vec<&str> = items.iter().map(|i| i.exe_name.as_str()).collect();
        assert_eq!(names, vec!["code.exe", "chrome.exe", "notepad.exe"]);
        assert!(items[0].pinned && items[1].pinned);
        assert!(!items[2].pinned, "a running application nobody pinned is not pinned");
    }

    #[test]
    fn a_pinned_application_that_is_running_appears_once_and_keeps_its_windows() {
        let running = group(&[
            window(1, "Tab one", "C:\\x\\chrome.exe"),
            window(2, "Tab two", "C:\\x\\chrome.exe"),
        ]);
        // Pinned by a differently-spelled path, which is the normal case: the pin comes
        // from a Start Menu shortcut and the window from the running process.
        let items = merge(&["D:\\Apps\\Chrome.EXE".into()], running);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].hwnds, vec![1, 2]);
        assert!(items[0].pinned);
        assert_eq!(items[0].label, "Chrome (2 windows)", "the running label is kept");
        assert_eq!(items[0].exe_path, "D:\\Apps\\Chrome.EXE", "the pinned path is kept");
    }

    #[test]
    fn a_pinned_application_that_is_not_running_still_gets_an_icon() {
        let items = merge(&["C:\\x\\code.exe".into()], Vec::new());
        assert_eq!(items.len(), 1);
        assert!(items[0].hwnds.is_empty(), "nothing to raise, so a click must launch it");
        assert_eq!(items[0].label, "Code");
        // The pinned path is what gets launched, so it has to survive the merge intact.
        assert_eq!(items[0].exe_path, "C:\\x\\code.exe");
    }

    #[test]
    fn a_duplicate_pin_gives_one_icon() {
        let items = merge(&["C:\\a\\code.exe".into(), "C:\\b\\Code.exe".into()], Vec::new());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].exe_path, "C:\\a\\code.exe", "the first pin wins");
    }

    #[test]
    fn an_empty_pin_is_ignored() {
        assert!(merge(&[String::new()], Vec::new()).is_empty());
    }

    #[test]
    fn merging_nothing_leaves_the_running_order_alone() {
        let running = group(&[
            window(1, "Notes", "C:\\y\\notepad.exe"),
            window(2, "Tab", "C:\\x\\chrome.exe"),
        ]);
        assert_eq!(merge(&[], running.clone()), running);
    }

    #[test]
    fn pinning_adds_and_pinning_again_removes() {
        let mut pinned = Vec::new();
        assert!(toggle_pin(&mut pinned, "C:\\x\\code.exe"));
        assert_eq!(pinned, vec!["C:\\x\\code.exe".to_string()]);
        // Unpinning matches on the name, so a different spelling of the same
        // application still finds the entry.
        assert!(!toggle_pin(&mut pinned, "D:\\other\\CODE.EXE"));
        assert!(pinned.is_empty());
    }

    #[test]
    fn pinning_something_with_no_name_does_nothing() {
        let mut pinned = Vec::new();
        assert!(!toggle_pin(&mut pinned, ""));
        assert!(pinned.is_empty());
    }

    #[test]
    fn reordering_moves_an_entry_and_clamps_past_the_ends() {
        let mut pinned: Vec<String> =
            ["a.exe", "b.exe", "c.exe"].iter().map(|s| s.to_string()).collect();
        reorder(&mut pinned, 2, 0);
        assert_eq!(pinned, vec!["c.exe", "a.exe", "b.exe"]);
        // Dragged off the right-hand end: "last", not ignored.
        reorder(&mut pinned, 0, 99);
        assert_eq!(pinned, vec!["a.exe", "b.exe", "c.exe"]);
    }

    #[test]
    fn reordering_from_nowhere_is_a_no_op() {
        let mut pinned: Vec<String> = vec!["a.exe".into()];
        reorder(&mut pinned, 5, 0);
        reorder(&mut pinned, 0, 0);
        assert_eq!(pinned, vec!["a.exe"]);
        reorder(&mut Vec::new(), 0, 1);
    }

    #[test]
    fn a_cursor_far_from_the_dock_leaves_it_at_rest() {
        let resting = layout(4, 500.0, 48.0, 8.0, None, 120.0, 24.0);
        let far = layout(4, 500.0, 48.0, 8.0, Some(5000.0), 120.0, 24.0);
        assert_eq!(resting, far);
    }
}
