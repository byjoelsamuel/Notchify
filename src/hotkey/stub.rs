//! Non-Windows placeholder, so the portable half compiles and tests on a Linux host.

use super::Hotkey;

pub struct HotkeyBridge;

impl HotkeyBridge {
    pub fn spawn(_hotkey: Option<Hotkey>) -> Self {
        Self
    }

    pub fn set(&self, _hotkey: Option<Hotkey>) {}

    pub fn pressed(&self) -> bool {
        false
    }
}
