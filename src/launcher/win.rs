//! Finding installed applications, and starting one.
//!
//! The Start Menu is the index Windows already maintains: every installer puts a
//! shortcut there, it is in the user's own language, and reading it needs no
//! permissions and no background indexer of our own.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::Entry;

/// How deep to walk. Start Menu trees are a folder per vendor, occasionally one more,
/// and a bounded walk cannot be led in circles by a reparse point.
const MAX_DEPTH: u32 = 4;
/// A guard against pathological trees; the real figure is a few hundred.
const MAX_ENTRIES: usize = 4000;

/// Scans the Start Menu once, in the background.
///
/// Once rather than on every keystroke: the tree barely changes within a session, and
/// walking it takes long enough to be felt if it happened while typing.
pub struct Index {
    entries: Arc<Mutex<Vec<Entry>>>,
}

impl Index {
    pub fn spawn() -> Self {
        let entries: Arc<Mutex<Vec<Entry>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&entries);
        std::thread::Builder::new()
            .name("notchify-launcher".into())
            .spawn(move || {
                let found = scan();
                if let Ok(mut slot) = sink.lock() {
                    *slot = found;
                }
            })
            .ok();
        Self { entries }
    }

    /// The index as it stands. Empty until the scan finishes, which the view shows as
    /// "still looking" rather than "nothing found".
    pub fn entries(&self) -> Vec<Entry> {
        self.entries.lock().map(|e| e.clone()).unwrap_or_default()
    }

    pub fn ready(&self) -> bool {
        self.entries.lock().map(|e| !e.is_empty()).unwrap_or(false)
    }
}

/// Both Start Menus: the user's own and the one shared by every account.
fn roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(program_data) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    roots
}

fn scan() -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    for root in roots() {
        walk(&root, 0, &mut found);
    }

    // The same application is usually in both Start Menus. Keep one of each name.
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    found
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<Entry>) {
    if depth > MAX_DEPTH || out.len() >= MAX_ENTRIES {
        return;
    }
    let Ok(listing) = std::fs::read_dir(dir) else { return };

    for item in listing.flatten() {
        if out.len() >= MAX_ENTRIES {
            return;
        }
        let path = item.path();
        // `file_type` rather than `metadata`, so a link is not followed to decide this.
        let Ok(kind) = item.file_type() else { continue };

        if kind.is_dir() {
            walk(&path, depth + 1, out);
            continue;
        }

        let extension =
            path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        if extension != "lnk" && extension != "url" {
            continue;
        }
        // Uninstallers and help files sit beside the applications and are never what
        // anyone is reaching for from a launcher.
        let Some(name) = path.file_stem().and_then(|n| n.to_str()) else { continue };
        if is_noise(name) {
            continue;
        }
        let Some(path) = path.to_str() else { continue };
        out.push(Entry { name: name.to_string(), path: path.to_string() });
    }
}

/// Shortcuts that are in the Start Menu but are not applications anyone launches.
fn is_noise(name: &str) -> bool {
    const NOISE: [&str; 6] = ["uninstall", "readme", "release notes", "help", "licence", "license"];
    let lower = name.to_ascii_lowercase();
    NOISE.iter().any(|n| lower.contains(n))
}

/// Starts an entry through the shell, which is what resolves a `.lnk` and picks the
/// right handler for a `.url`.
pub fn launch(path: &str) -> bool {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // Safety: both strings are NUL-terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(wide.as_ptr()), None, None, SW_SHOWNORMAL)
    };
    // ShellExecuteW returns a fake HINSTANCE; anything above 32 means it started.
    result.0 as usize > 32
}
