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

pub struct HotkeyBridge {
    presses: Arc<Vec<AtomicUsize>>,
    /// The worker's thread id, 0 until it has started. Needed to wake the message loop,
    /// which is otherwise blocked in `GetMessageW` and would not see a channel send.
    thread_id: Arc<AtomicU32>,
    changes: Sender<(usize, Option<Hotkey>)>,
}

impl HotkeyBridge {
    /// Starts the worker with one slot per binding. A `None` binding means nothing is
    /// registered for it, which is what the config's "off" state becomes.
    ///
    /// All of them share one thread: `RegisterHotKey` ids are per-thread, so the slot
    /// index is the id and one message loop serves the lot.
    pub fn spawn(bindings: &[Option<Hotkey>]) -> Self {
        let presses: Arc<Vec<AtomicUsize>> =
            Arc::new(bindings.iter().map(|_| AtomicUsize::new(0)).collect());
        let thread_id = Arc::new(AtomicU32::new(0));
        let (tx, rx) = mpsc::channel();

        let initial: Vec<Option<Hotkey>> = bindings.to_vec();
        let worker_presses = Arc::clone(&presses);
        let worker_thread_id = Arc::clone(&thread_id);
        std::thread::Builder::new()
            .name("notchify-hotkey".into())
            .spawn(move || run(initial, worker_presses, worker_thread_id, rx))
            .ok();

        Self { presses, thread_id, changes: tx }
    }

    /// Replaces the combination in one slot.
    pub fn set(&self, slot: usize, hotkey: Option<Hotkey>) {
        if self.changes.send((slot, hotkey)).is_err() {
            return;
        }
        self.wake();
    }

    /// Whether a slot's hotkey has been pressed since the last call.
    ///
    /// Collapses several presses into one: these drive toggles and one-shot actions, and
    /// a burst arriving between two frames should not fire repeatedly or leave a toggle
    /// in whichever state an even or odd count happens to imply.
    pub fn pressed(&self, slot: usize) -> bool {
        self.presses.get(slot).is_some_and(|p| p.swap(0, Ordering::AcqRel) > 0)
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
        for slot in 0..self.presses.len() {
            self.set(slot, None);
        }
    }
}

fn run(
    initial: Vec<Option<Hotkey>>,
    presses: Arc<Vec<AtomicUsize>>,
    thread_id: Arc<AtomicU32>,
    changes: mpsc::Receiver<(usize, Option<Hotkey>)>,
) {
    unsafe {
        thread_id.store(windows::Win32::System::Threading::GetCurrentThreadId(), Ordering::Release);
    }

    // Slot index plus one, so that id 0 is never used.
    let mut registered: Vec<bool> =
        initial.iter().enumerate().map(|(i, h)| register(i as i32 + 1, *h)).collect();
    // A combination another application already owns is refused, and the only symptom
    // is a hotkey that quietly does nothing, so say which ones were taken.
    for (slot, taken) in registered.iter().enumerate() {
        if !taken && initial.get(slot).copied().flatten().is_some() {
            crate::diag::diag!(
                "hotkey slot {slot} refused: the combination is already owned by another application"
            );
        }
    }

    loop {
        let mut msg = MSG::default();
        // Blocking. Returns 0 on WM_QUIT and -1 on error, and neither is worth looping
        // on, so both end the thread.
        let result = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if result.0 <= 0 {
            break;
        }

        if msg.message == WM_HOTKEY {
            // wParam carries the id the registration was made with.
            let slot = msg.wParam.0.wrapping_sub(1);
            if let Some(counter) = presses.get(slot) {
                counter.fetch_add(1, Ordering::AcqRel);
            }
        }

        // Any message is a chance to look at the channel; `wake` sends WM_APP purely to
        // cause one.
        // Only the last change per slot matters; earlier ones in the same burst are
        // already stale.
        let mut latest: Vec<Option<Option<Hotkey>>> = vec![None; registered.len()];
        let mut disconnected = false;
        loop {
            match changes.try_recv() {
                Ok((slot, next)) => {
                    if let Some(entry) = latest.get_mut(slot) {
                        *entry = Some(next);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        for (slot, change) in latest.into_iter().enumerate() {
            let Some(next) = change else { continue };
            let id = slot as i32 + 1;
            if registered[slot] {
                unsafe {
                    let _ = UnregisterHotKey(None, id);
                }
            }
            registered[slot] = register(id, next);
            if !registered[slot] && next.is_some() {
                crate::diag::diag!("hotkey slot {slot} refused on change: already in use");
            }
        }
        if disconnected {
            break;
        }
    }

    for (slot, was_registered) in registered.into_iter().enumerate() {
        if was_registered {
            unsafe {
                let _ = UnregisterHotKey(None, slot as i32 + 1);
            }
        }
    }
}

/// Registers a combination against this thread, reporting whether it took.
///
/// Failure is normal rather than exceptional: another application may already hold the
/// combination, and there is nothing to do about it but carry on without one.
fn register(id: i32, hotkey: Option<Hotkey>) -> bool {
    let Some(hotkey) = hotkey else { return false };
    unsafe {
        RegisterHotKey(None, id, HOT_KEY_MODIFIERS(hotkey.mods | MOD_NOREPEAT), hotkey.vk).is_ok()
    }
}
