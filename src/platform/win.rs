//! Win32 glue: acrylic, window shaping, overlay window styles, monitor geometry.

use std::ffi::c_void;

use windows::core::{s, BOOL};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, HRGN,
    MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos,
    GWL_EXSTYLE, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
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
        let Some(proc) = GetProcAddress(user32.into(), s!("SetWindowCompositionAttribute"))
        else {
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
        set_attr(as_hwnd(hwnd), &mut data).as_bool()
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
pub fn clip_to_rounded_rect(hwnd: isize, r: PxRect, radius: i32) {
    unsafe {
        // The region is consumed by SetWindowRgn on success, so it must not be deleted
        // here. CreateRoundRectRgn's right/bottom bounds are exclusive.
        let rgn = CreateRoundRectRgn(
            r.x,
            r.y,
            r.x + r.w + 1,
            r.y + r.h + 1,
            radius.max(1) * 2,
            radius.max(1) * 2,
        );
        if rgn.is_invalid() {
            return;
        }
        if SetWindowRgn(as_hwnd(hwnd), Some(rgn), true) == 0 {
            // Ownership was not transferred, so the region would otherwise leak — and
            // this runs whenever the shape changes, so a leak here is not small.
            let _ = DeleteObject(rgn.into());
        }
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
        let wanted = current
            | WS_EX_TOOLWINDOW.0
            | WS_EX_NOACTIVATE.0
            | WS_EX_TOPMOST.0;
        SetWindowLongPtrW(h, GWL_EXSTYLE, wanted as isize);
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

/// The full bounds of the monitor the window is on, in physical pixels. The notch sits
/// against the physical top edge, so this is the monitor rectangle and not the work
/// area, which excludes the taskbar.
pub fn screen_for_window(hwnd: isize) -> PxRect {
    unsafe {
        let monitor = MonitorFromWindow(as_hwnd(hwnd), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let m = info.rcMonitor;
            PxRect::new(m.left, m.top, m.right - m.left, m.bottom - m.top)
        } else {
            PxRect::new(0, 0, 1920, 1080)
        }
    }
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
