//! Win32 glue: acrylic, window shaping, overlay window styles, monitor geometry.

use std::ffi::c_void;

use windows::core::{s, BOOL};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmEnableBlurBehindWindow, DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND,
};
use windows::Win32::Graphics::Gdi::{
    CreatePolygonRgn, CreateRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW,
    MonitorFromPoint, SetWindowRgn, HDC, HMONITOR, HRGN, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, WINDING,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
    SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use super::PxRect;

fn as_hwnd(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

// ---------------------------------------------------------------------------
// Acrylic
// ---------------------------------------------------------------------------

// `SetWindowCompositionAttribute` is undocumented but stable since Windows 10 and is
// the only way to get acrylic on an arbitrary HWND. It is resolved at run time rather
// than linked, so a future Windows that drops it degrades to a plain translucent panel
// instead of failing to start.
const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
/// Without this the gradient colour is ignored and the panel reads as flat grey.
const ACCENT_FLAG_APPLY_TINT: u32 = 2;

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    /// ABGR, not ARGB. Getting this backwards tints the notch the complement of what
    /// you asked for, which is a confusing bug to chase visually.
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

/// Applies acrylic blur-behind to the window. `tint` is 0xAARRGGBB; it is converted to
/// the ABGR the API expects. Returns false when the entry point is missing, so the
/// caller can fall back to painting an opaque panel.
pub fn apply_acrylic(hwnd: isize, tint: u32) -> bool {
    unsafe {
        let Ok(user32) = GetModuleHandleA(s!("user32.dll")) else {
            return false;
        };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let set_attr: SetWindowCompositionAttributeFn = std::mem::transmute(proc);

        let a = (tint >> 24) & 0xFF;
        let r = (tint >> 16) & 0xFF;
        let g = (tint >> 8) & 0xFF;
        let b = tint & 0xFF;
        let abgr = (a << 24) | (b << 16) | (g << 8) | r;

        let mut policy = AccentPolicy {
            accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            accent_flags: ACCENT_FLAG_APPLY_TINT,
            gradient_color: abgr,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: &mut policy as *mut _ as *mut c_void,
            cb_data: std::mem::size_of::<AccentPolicy>(),
        };
        if set_attr(as_hwnd(hwnd), &mut data).as_bool() {
            return true;
        }

        // The compositor refused the acrylic. Fall back to plain per-pixel alpha, which
        // is what actually makes the window transparent: an ordinary window is
        // composited as opaque, so without one of these the parts the panel does not
        // paint come out black rather than showing the desktop.
        enable_per_pixel_alpha(hwnd)
    }
}

/// Enables per-pixel alpha on a window without blurring anything behind it.
///
/// `DwmEnableBlurBehindWindow` with an empty blur region is the long-standing way to
/// ask DWM to respect the alpha channel of a window it would otherwise composite as
/// opaque. Returns false if DWM declines, in which case the caller paints an opaque
/// panel instead and the overlay still works, just without the glass.
fn enable_per_pixel_alpha(hwnd: isize) -> bool {
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        if region.is_invalid() {
            return false;
        }
        let blur = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: true.into(),
            hRgnBlur: region,
            fTransitionOnMaximized: false.into(),
        };
        let ok = DwmEnableBlurBehindWindow(as_hwnd(hwnd), &blur).is_ok();
        // DWM copies the region, so this one is ours to free either way.
        let _ = DeleteObject(region.into());
        ok
    }
}

/// Asks DWM to round the window's own corners. Only visible where the window is not
/// already clipped by a region, but harmless to set and it tidies up the collapsed pill
/// on builds where the region call fails.
pub fn round_window_corners(hwnd: isize) {
    unsafe {
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            as_hwnd(hwnd),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const c_void,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}

// ---------------------------------------------------------------------------
// Shaping
// ---------------------------------------------------------------------------

/// Clips the window to a rounded rectangle, in physical pixels relative to the window's
/// top-left corner.
///
/// This is what makes the notch feel like a notch rather than a floating box: the window
/// itself stays at its full expanded size for the whole session, so there is no resizing
/// mid-animation, but Windows only draws and only hit-tests inside the region. Clicks
/// outside it reach whatever is behind, and the acrylic blur is clipped to the shape
/// instead of covering a large transparent rectangle.
#[must_use]
pub fn clip_to_rounded_rect(hwnd: isize, r: PxRect, radius: i32) -> bool {
    unsafe {
        // The region is consumed by SetWindowRgn on success, so it must not be deleted
        // here. CreateRoundRectRgn's right/bottom bounds are exclusive.
        //
        // An empty rectangle has to go through CreateRectRgn: the +1 below would turn it
        // into a one-pixel region, and the hidden dock would leave a stray clickable dot
        // in the corner of its window.
        let rgn = if r.w <= 0 || r.h <= 0 {
            CreateRectRgn(0, 0, 0, 0)
        } else {
            // The same squircle the panel paints, traced as a polygon. A round-rect
            // region is a circular corner, which is tighter than the superellipse the
            // glass draws, so it would shear the corners off the very thing it is
            // meant to be clipping to. The outline comes from `glass` so there is one
            // definition of the shape rather than two that drift apart.
            //
            // The +1 matches the exclusive right and bottom bounds the region API uses.
            let outline = crate::glass::squircle_outline(
                r.x as f32,
                r.y as f32,
                (r.w + 1) as f32,
                (r.h + 1) as f32,
                radius.max(1) as f32,
            );
            let points: Vec<POINT> = outline
                .into_iter()
                .map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 })
                .collect();
            if points.len() < 3 {
                return false;
            }
            CreatePolygonRgn(&points, WINDING)
        };
        if rgn.is_invalid() {
            return false;
        }
        if SetWindowRgn(as_hwnd(hwnd), Some(rgn), true) == 0 {
            // Ownership was not transferred, so the region would otherwise leak, and
            // this runs whenever the shape changes, so a leak here is not small.
            let _ = DeleteObject(rgn.into());
            return false;
        }
        true
    }
}

/// Drops any region, restoring the full window rectangle.
#[allow(dead_code)] // Kept for the dock, which is unshaped.
pub fn clear_clip(hwnd: isize) {
    unsafe {
        let _ = SetWindowRgn(as_hwnd(hwnd), Some(HRGN::default()), true);
    }
}

// ---------------------------------------------------------------------------
// Window styles
// ---------------------------------------------------------------------------

/// Turns an ordinary window into an overlay: no taskbar button, no Alt-Tab entry, and
/// no focus stealing when clicked.
///
/// `WS_EX_NOACTIVATE` is the important one. Without it, clicking the notch to pause
/// music takes focus away from whatever you were typing in, which makes the panel
/// actively annoying to use.
pub fn make_overlay_window(hwnd: isize) {
    unsafe {
        let h = as_hwnd(hwnd);
        let current = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let wanted = current | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0;
        if wanted == current {
            return;
        }
        SetWindowLongPtrW(h, GWL_EXSTYLE, wanted as isize);
        // An extended-style change is not read back until the frame is recalculated.
        // Without this the window keeps the styles it was created with, so the taskbar
        // button stays and clicking the panel still steals focus.
        let _ = SetWindowPos(
            h,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    round_window_corners(hwnd);
}

/// Re-asserts topmost. Worth calling periodically: other always-on-top windows, and
/// full-screen apps in particular, can push an overlay down the Z-order.
pub fn set_topmost(hwnd: isize) {
    unsafe {
        let _ = SetWindowPos(
            as_hwnd(hwnd),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

// ---------------------------------------------------------------------------
// Geometry and input
// ---------------------------------------------------------------------------

/// The bounding box of every monitor, in physical pixels.
///
/// The origin can be negative: the primary monitor is always at 0,0, so anything above
/// or to the left of it sits at negative coordinates.
pub fn virtual_screen() -> PxRect {
    unsafe {
        PxRect::new(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// The primary monitor's work area in physical pixels: the screen without the taskbar.
///
/// The notch wants the physical top edge, but the dock wants this, so that it sits above
/// the taskbar instead of underneath it.
pub fn primary_work_area() -> PxRect {
    unsafe { work_area_of(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)) }
}

/// The work area of the monitor holding a point, or of the nearest one if the point is
/// off every monitor.
///
/// The work area rather than the bounds, because the dock sits above the taskbar, and
/// nearest rather than none, because the dock has to be somewhere: a cursor momentarily
/// outside every monitor must not leave it stranded.
pub fn work_area_at(x: i32, y: i32) -> PxRect {
    unsafe { work_area_of(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)) }
}

/// # Safety
/// `monitor` must be a live monitor handle, or null for the fallback.
unsafe fn work_area_of(monitor: HMONITOR) -> PxRect {
    unsafe {
        let mut info =
            MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let w = info.rcWork;
            PxRect::new(w.left, w.top, w.right - w.left, w.bottom - w.top)
        } else {
            primary_screen()
        }
    }
}

/// Finds one of our own windows by its exact title.
///
/// eframe does not expose the raw window handle of a child viewport, and the dock needs
/// one: acrylic, the overlay styles and the region clipping are all `HWND` operations.
/// Matching on title is restricted to this process, so it cannot pick up a window
/// belonging to anything else.
pub fn find_own_window(title: &str) -> Option<isize> {
    struct Search {
        wanted: Vec<u16>,
        process: u32,
        found: Option<isize>,
    }

    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        let search = unsafe { &mut *(data.0 as *mut Search) };

        let mut process = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut process)) };
        if process != search.process {
            return true.into();
        }

        let mut buffer = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut buffer) } as usize;
        if buffer[..len] == search.wanted[..] {
            search.found = Some(hwnd.0 as isize);
            return false.into();
        }
        true.into()
    }

    let mut search = Search {
        wanted: title.encode_utf16().collect(),
        process: unsafe { GetCurrentProcessId() },
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut search as isize));
    }
    search.found
}

/// Cursor position in physical screen pixels.
///
/// The notch needs this because the window only receives mouse messages inside its
/// region: once collapsed, egui cannot see a cursor that is merely nearby. Polling the
/// global position is what allows the panel to react before the cursor arrives.
pub fn cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok()?;
        Some((p.x, p.y))
    }
}

/// Primary monitor bounds in physical pixels, without needing a window. Used to place
/// the overlay before it is created.
pub fn primary_screen() -> PxRect {
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        PxRect::new(0, 0, w, h)
    }
}

/// System DPI scale (1.0 at 96 DPI). Used only to convert the pre-creation window
/// position into the logical points eframe expects; per-monitor DPI is handled by egui
/// itself once the window exists.
pub fn system_scale() -> f32 {
    unsafe { GetDpiForSystem() as f32 / 96.0 }
}

/// Every attached monitor's bounds, in physical pixels.
pub fn monitors() -> Vec<PxRect> {
    let mut found: Vec<PxRect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&mut found as *mut Vec<PxRect> as isize),
        );
    }
    if found.is_empty() {
        found.push(primary_screen());
    }
    found
}

/// `EnumDisplayMonitors` callback. The `LPARAM` is the `Vec` this enumeration was
/// started with, and nothing else holds a reference to it for the duration.
unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    if let Some(bounds) = unsafe { monitor_bounds(monitor) } {
        let out = unsafe { &mut *(data.0 as *mut Vec<PxRect>) };
        out.push(bounds);
    }
    true.into()
}

/// # Safety
/// `monitor` must be a live monitor handle.
unsafe fn monitor_bounds(monitor: HMONITOR) -> Option<PxRect> {
    unsafe {
        let mut info =
            MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let m = info.rcMonitor;
        Some(PxRect::new(m.left, m.top, m.right - m.left, m.bottom - m.top))
    }
}

/// The window's current outer rectangle in physical screen pixels.
pub fn window_rect(hwnd: isize) -> Option<PxRect> {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(as_hwnd(hwnd), &mut r).ok()?;
        Some(PxRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))
    }
}

/// Moves and resizes the window without touching its Z-order or activating it.
///
/// Both at once: crossing to a monitor at a different scale changes the physical size
/// the overlay needs as well as where it sits, and doing them in two calls shows a
/// frame at the wrong size in between.
pub fn set_window_rect(hwnd: isize, r: PxRect) {
    unsafe {
        let _ =
            SetWindowPos(as_hwnd(hwnd), None, r.x, r.y, r.w, r.h, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}
