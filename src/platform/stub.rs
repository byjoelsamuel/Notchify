//! No-op platform layer for non-Windows builds. The app does not run here; this exists
//! so `cargo test` on a Linux host still compiles the crate and runs the portable
//! modules.

use super::PxRect;

pub fn apply_acrylic(_hwnd: isize, _tint: u32) -> bool {
    false
}

pub fn clip_to_rounded_rect(_hwnd: isize, _r: PxRect, _radius: i32) -> bool {
    false
}

pub fn clear_clip(_hwnd: isize) {}

pub fn make_overlay_window(_hwnd: isize) {}

pub fn primary_screen() -> PxRect {
    PxRect::new(0, 0, 1920, 1080)
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    None
}

pub fn set_topmost(_hwnd: isize) {}

pub fn system_scale() -> f32 {
    1.0
}

pub fn round_window_corners(_hwnd: isize) {}

pub fn monitors() -> Vec<PxRect> {
    vec![primary_screen()]
}

pub fn window_rect(_hwnd: isize) -> Option<PxRect> {
    None
}

pub fn set_window_rect(_hwnd: isize, _r: PxRect) {}

pub fn find_own_window(_title: &str) -> Option<isize> {
    None
}

pub fn primary_work_area() -> PxRect {
    primary_screen()
}

pub fn work_area_at(_x: i32, _y: i32) -> PxRect {
    primary_screen()
}

pub fn virtual_screen() -> PxRect {
    primary_screen()
}
