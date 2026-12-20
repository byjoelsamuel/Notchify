//! Non-Windows placeholder, so the portable half compiles and tests on a Linux host.

use super::{DockItem, Icon};

pub struct DockBridge;

impl DockBridge {
    pub fn spawn() -> Self {
        Self
    }

    pub fn items(&self) -> Vec<DockItem> {
        Vec::new()
    }

    pub fn icon(&self, _exe_path: &str) -> Option<std::sync::Arc<Icon>> {
        None
    }

    pub fn activate(&self, _hwnd: isize) {}
}
