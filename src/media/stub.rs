//! Non-Windows placeholder so the crate compiles for `cargo test` on a Linux host.

use super::{Command, Snapshot};

pub struct MediaBridge;

impl MediaBridge {
    pub fn spawn() -> Self {
        Self
    }

    pub fn latest(&self) -> Option<Snapshot> {
        None
    }

    pub fn send(&self, _cmd: Command) {}
}
