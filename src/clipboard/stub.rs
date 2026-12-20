//! Non-Windows placeholder, so the portable half compiles and tests on a Linux host.

use std::sync::{Arc, Mutex};

use super::History;

pub struct ClipboardBridge {
    history: Arc<Mutex<History>>,
}

impl ClipboardBridge {
    pub fn spawn(capacity: usize) -> Self {
        Self { history: Arc::new(Mutex::new(History::new(capacity))) }
    }

    pub fn history(&self) -> &Arc<Mutex<History>> {
        &self.history
    }

    pub fn set_text(&self, _text: &str) {}
}
