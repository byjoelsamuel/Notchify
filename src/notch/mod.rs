//! The notch: geometry, the expand/collapse state machine, and painting.

pub mod layout;
pub mod text;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod settings;

#[cfg(windows)]
pub use app::NotchApp;
