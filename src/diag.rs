//! A startup log, written next to the config.
//!
//! The overlay has no console in a release build and no window to print into, so when
//! something does not appear on screen there is nothing to go on. This records the few
//! facts that distinguish the ways it can fail: whether the window handle was obtained,
//! whether the compositor accepted the blur, and whether the shape was applied. All of
//! them are invisible from a screenshot and each produces the same symptom, a black
//! rectangle, so guessing between them is not possible without this.

use std::fmt::Arguments;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Rewritten on each launch rather than appended to, so the file stays small and always
/// describes the run the user is looking at.
static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

fn path() -> Option<&'static PathBuf> {
    PATH.get_or_init(|| {
        let dir = crate::config::config_dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        let file = dir.join("notchify.log");
        // Truncate now, at the first write of the process.
        std::fs::write(&file, b"").ok()?;
        Some(file)
    })
    .as_ref()
}

/// Appends one line. Silent on failure: diagnostics must never be the reason the
/// overlay does not start.
pub fn log(args: Arguments<'_>) {
    let Some(path) = path() else { return };
    let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path) else { return };
    let _ = writeln!(file, "{args}");
}

macro_rules! diag {
    ($($arg:tt)*) => { $crate::diag::log(format_args!($($arg)*)) };
}

pub(crate) use diag;
