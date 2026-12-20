//! Watching the clipboard.
//!
//! `AddClipboardFormatListener` needs a window to deliver `WM_CLIPBOARDUPDATE` to, and
//! the overlay's own window belongs to eframe, which does not pass unknown messages on.
//! So this is a message-only window on a thread of its own: no pixels, no taskbar
//! presence, and a message loop that exists purely to receive clipboard notifications.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    RegisterClassW, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE,
    WNDCLASSW,
};

use super::History;

/// `CF_UNICODETEXT`. Defined here rather than pulled in from the OLE bindings for one
/// integer.
const CF_UNICODETEXT: u32 = 13;

/// A clipboard value larger than this is not even read out of the clipboard. The history
/// would reject it anyway, and copying several megabytes across only to drop it is work
/// for nothing.
const MAX_READ_BYTES: usize = 2 * super::MAX_ENTRY_BYTES;

thread_local! {
    /// The history the window on this thread writes into. The window procedure runs on
    /// the thread that created the window, so this needs no locking of its own.
    static SINK: RefCell<Option<Arc<Mutex<History>>>> = const { RefCell::new(None) };
}

pub struct ClipboardBridge {
    history: Arc<Mutex<History>>,
    /// The watcher window, 0 until it exists. Needed to wake the loop, which is blocked
    /// in `GetMessageW` and would not notice a channel send.
    hwnd: Arc<AtomicIsize>,
    outgoing: Sender<String>,
}

impl ClipboardBridge {
    pub fn spawn(capacity: usize) -> Self {
        let history = Arc::new(Mutex::new(History::new(capacity)));
        let hwnd = Arc::new(AtomicIsize::new(0));
        let (tx, rx) = mpsc::channel();

        let worker_history = Arc::clone(&history);
        let worker_hwnd = Arc::clone(&hwnd);
        std::thread::Builder::new()
            .name("notchify-clipboard".into())
            .spawn(move || run(worker_history, worker_hwnd, rx))
            .ok();

        Self { history, hwnd, outgoing: tx }
    }

    pub fn history(&self) -> &Arc<Mutex<History>> {
        &self.history
    }

    /// Puts a value back on the clipboard.
    ///
    /// Handed to the watcher thread rather than done here: `OpenClipboard` fails while
    /// another application holds the clipboard, and the retry that needs belongs
    /// anywhere but the UI thread.
    pub fn set_text(&self, text: &str) {
        if self.outgoing.send(text.to_owned()).is_err() {
            return;
        }
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(Some(as_hwnd(raw)), WM_APP, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn as_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut std::ffi::c_void)
}

fn run(
    history: Arc<Mutex<History>>,
    hwnd_slot: Arc<AtomicIsize>,
    outgoing: mpsc::Receiver<String>,
) {
    SINK.with(|sink| *sink.borrow_mut() = Some(Arc::clone(&history)));

    let Some(hwnd) = create_window() else { return };
    hwnd_slot.store(hwnd.0 as isize, Ordering::Release);

    // Registration can fail if another listener chain is in a bad state. The history
    // then simply stays as whatever `set_text` puts in it.
    unsafe {
        let _ = AddClipboardFormatListener(hwnd);
    }

    // Seed with whatever is on the clipboard already, so the history is not empty until
    // the user next copies something.
    if let Some(text) = read_clipboard_text() {
        if let Ok(mut h) = history.lock() {
            h.push(&text);
        }
    }

    loop {
        let mut msg = MSG::default();
        let result = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if result.0 <= 0 {
            break;
        }
        unsafe {
            DispatchMessageW(&msg);
        }

        let mut disconnected = false;
        loop {
            match outgoing.try_recv() {
                Ok(text) => write_clipboard_text(&text),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            break;
        }
    }

    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn create_window() -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = w!("NotchifyClipboardWatcher");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Zero means it was already registered, which is fine: the class is ours and the
        // procedure is the same.
        RegisterClassW(&wc);

        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        if let Some(text) = read_clipboard_text() {
            SINK.with(|sink| {
                if let Some(history) = sink.borrow().as_ref() {
                    if let Ok(mut h) = history.lock() {
                        h.push(&text);
                    }
                }
            });
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Reads the clipboard as text, or None when it holds something else.
///
/// Every failure is quiet: the clipboard is shared mutable state owned by whichever
/// application grabbed it last, so a failed open is an ordinary outcome.
fn read_clipboard_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = (|| {
            let handle: HANDLE = GetClipboardData(CF_UNICODETEXT).ok()?;
            let global = HGLOBAL(handle.0);

            let bytes = GlobalSize(global);
            if bytes == 0 || bytes > MAX_READ_BYTES {
                return None;
            }

            let ptr = GlobalLock(global) as *const u16;
            if ptr.is_null() {
                return None;
            }
            // The stored value is NUL-terminated; `GlobalSize` can be larger than the
            // string because the allocation is rounded up.
            let max_units = bytes / 2;
            let mut units = Vec::with_capacity(max_units);
            for i in 0..max_units {
                let unit = *ptr.add(i);
                if unit == 0 {
                    break;
                }
                units.push(unit);
            }
            let _ = GlobalUnlock(global);

            String::from_utf16(&units).ok()
        })();
        let _ = CloseClipboard();
        text
    }
}

/// Replaces the clipboard contents.
///
/// `SetClipboardData` takes ownership of the allocation on success, so the free here is
/// only on the failure path.
fn write_clipboard_text(text: &str) {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    let bytes = units.len() * 2;

    unsafe {
        let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes) else { return };
        let ptr = GlobalLock(global) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(Some(global));
            return;
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
        let _ = GlobalUnlock(global);

        if OpenClipboard(None).is_err() {
            let _ = GlobalFree(Some(global));
            return;
        }
        let ok = EmptyClipboard().is_ok()
            && SetClipboardData(CF_UNICODETEXT, Some(HANDLE(global.0))).is_ok();
        let _ = CloseClipboard();

        if !ok {
            let _ = GlobalFree(Some(global));
        }
    }
}
