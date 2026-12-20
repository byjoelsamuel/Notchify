//! Non-Windows placeholder, so the portable half compiles and tests on a Linux host.

use super::{SystemCommand, SystemState};

pub struct SystemBridge;

impl SystemBridge {
    pub fn spawn() -> Self {
        Self
    }

    pub fn latest(&self) -> Option<SystemState> {
        None
    }

    pub fn send(&self, _cmd: SystemCommand) {}
}
