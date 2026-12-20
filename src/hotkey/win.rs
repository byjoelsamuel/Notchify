//! Registering the global hotkey.
//!
//! `RegisterHotKey` delivers `WM_HOTKEY` to the thread that registered it, and the notch
//! has no message loop of its own to receive it: eframe owns the main thread's loop and
//! does not hand `WM_HOTKEY` on. So this is a thread whose only job is a message loop.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_HOTKEY,
};

use super::{Hotkey, MOD_NOREPEAT};

/// The hotkey's id. Ids are per-thread and this thread registers exactly one.
const HOTKEY_ID: i32 = 1;

pub struct HotkeyBridge {
    presses: Arc<AtomicUsize>,
    /// The worker's thread id, 0 until it has started. Needed to wake the message loop,
    /// which is otherwise blocked in `GetMessageW` and would not see a channel send.
    thread_id: Arc<AtomicU32>,
    changes: Sender<Option<Hotkey>>,
}

impl HotkeyBridge {
    /// Starts the worker. A `None` hotkey means none is registered, which is what the
    /// config's "off" state becomes.
    pub fn spawn(hotkey: Option<Hotkey>) -> Self {
        let presses = Arc::new(AtomicUsize::new(0));
        let thread_id = Arc::new(AtomicU32::new(0));
        let (tx, rx) = mpsc::channel();

        let worker_presses = Arc::clone(&presses);
        let worker_thread_id = Arc::clone(&thread_id);
        std::thread::Builder::new()
            .name("notchify-hotkey".into())
            .spawn(move || run(hotkey, worker_presses, worker_thread_id, rx))
            .ok();

        Self { presses, thread_id, changes: tx }
    }

    /// Replaces the registered combination.
    pub fn set(&self, hotkey: Option<Hotkey>) {
        if self.changes.send(hotkey).is_err() {
            return;
        }
        self.wake();
    }

    /// Whether the hotkey has been pressed since the last call.
    ///
    /// Collapses several presses into one: the panel is a toggle, and a burst of presses
    /// arriving between two frames should not leave it in whichever state an even or odd
    /// count happens to imply.
    pub fn pressed(&self) -> bool {
        self.presses.swap(0, Ordering::AcqRel) > 0
    }

    /// Nudges the worker out of `GetMessageW` so it looks at its channel.
    fn wake(&self) {
        let id = self.thread_id.load(Ordering::Acquire);
        if id == 0 {
            return;
        }
        unsafe {
            let _ = PostThreadMessageW(id, WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for HotkeyBridge {
    fn drop(&mut self) {
        // Ask the worker to unregister and exit. A hotkey left registered by a process
        // that has gone is released by Windows anyway, but not before the user has tried
        // the combination once and had nothing happen.
        self.set(None);
    }
}

fn run(
    initial: Option<Hotkey>,
    presses: Arc<AtomicUsize>,
    thread_id: Arc<AtomicU32>,
    changes: mpsc::Receiver<Option<Hotkey>>,
) {
    unsafe {
        thread_id.store(windows::Win32::System::Threading::GetCurrentThreadId(), Ordering::Release);
    }

    let mut registered = register(initial);

    loop {
        let mut msg = MSG::default();
        // Blocking. Returns 0 on WM_QUIT and -1 on error, and neither is worth looping
        // on, so both end the thread.
        let result = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if result.0 <= 0 {
            break;
        }

        if msg.message == WM_HOTKEY {
            presses.fetch_add(1, Ordering::AcqRel);
        }

        // Any message is a chance to look at the channel; `wake` sends WM_APP purely to
        // cause one.
        let mut latest = None;
        let mut disconnected = false;
        loop {
            match changes.try_recv() {
                Ok(next) => latest = Some(next),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if let Some(next) = latest {
            if registered {
                unsafe {
                    let _ = UnregisterHotKey(None, HOTKEY_ID);
                }
            }
            registered = register(next);
        }
        if disconnected {
            break;
        }
    }

    if registered {
        unsafe {
            let _ = UnregisterHotKey(None, HOTKEY_ID);
        }
    }
}

/// Registers a combination against this thread, reporting whether it took.
///
/// Failure is normal rather than exceptional: another application may already hold the
/// combination, and there is nothing to do about it but carry on without one.
fn register(hotkey: Option<Hotkey>) -> bool {
    let Some(hotkey) = hotkey else { return false };
    unsafe {
        RegisterHotKey(None, HOTKEY_ID, HOT_KEY_MODIFIERS(hotkey.mods | MOD_NOREPEAT), hotkey.vk)
            .is_ok()
    }
}
