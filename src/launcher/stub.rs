//! Non-Windows stand-in, so the ranking logic still compiles and tests on Linux.

use egui::Context;

#[derive(Default)]
pub struct Launcher;

impl Launcher {
    pub fn new() -> Self {
        Self
    }

    pub fn begin(&mut self) {}

    pub fn show(&mut self, _ctx: &Context) {}
}
