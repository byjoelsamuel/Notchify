//! Enumerating windows, extracting application icons, and bringing a window forward.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GetForegroundWindow, GetIconInfo, GetWindow, GetWindowLongPtrW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PrivateExtractIconsW,
    SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_OWNER, ICONINFO, SW_RESTORE, WS_EX_TOOLWINDOW,
};

use super::{group, DockItem, DockWindow, Icon};

/// How often the window list is rebuilt. A dock that lags a second behind a new window
/// is unremarkable; one that walks every top-level window every frame is not.
const POLL: Duration = Duration::from_millis(1000);

/// The icon size asked of the shell. Larger than the dock draws at, so a magnified icon
/// is still sampling down rather than up.
const ICON_PX: i32 = 64;

pub struct DockBridge {
    items: Arc<Mutex<Vec<DockItem>>>,
    /// Icons by executable path. The None entries matter: an executable whose icon could
    /// not be read must not be retried on every refresh.
    icons: Arc<Mutex<HashMap<String, Option<Arc<Icon>>>>>,
}

impl DockBridge {
    pub fn spawn() -> Self {
        let items = Arc::new(Mutex::new(Vec::new()));
        let icons = Arc::new(Mutex::new(HashMap::new()));

        let worker_items = Arc::clone(&items);
        let worker_icons = Arc::clone(&icons);
        std::thread::Builder::new()
            .name("notchify-dock".into())
            .spawn(move || run(worker_items, worker_icons))
            .ok();

        Self { items, icons }
    }

    pub fn items(&self) -> Vec<DockItem> {
        self.items.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn icon(&self, exe_path: &str) -> Option<Arc<Icon>> {
        self.icons.lock().ok()?.get(exe_path)?.clone()
    }

    /// Brings a window to the front, restoring it first if it is minimised.
    ///
    /// `SetForegroundWindow` is refused outright for a process that is not already the
    /// foreground one, and the overlay never is: it is `WS_EX_NOACTIVATE`. Attaching to
    /// the current foreground thread's input queue for the duration of the call is the
    /// documented way around that.
    pub fn activate(&self, hwnd: isize) {
        let target = HWND(hwnd as *mut std::ffi::c_void);
        unsafe {
            if IsIconic(target).as_bool() {
                let _ = ShowWindow(target, SW_RESTORE);
            }

            let foreground = GetForegroundWindow();
            let their_thread = GetWindowThreadProcessId(foreground, None);
            let our_thread = GetCurrentThreadId();

            let attached = their_thread != 0
                && their_thread != our_thread
                && AttachThreadInput(our_thread, their_thread, true).as_bool();

            let _ = SetForegroundWindow(target);

            if attached {
                let _ = AttachThreadInput(our_thread, their_thread, false);
            }
        }
    }
}

fn run(items: Arc<Mutex<Vec<DockItem>>>, icons: Arc<Mutex<HashMap<String, Option<Arc<Icon>>>>>) {
    loop {
        let windows = enumerate();
        let grouped = group(&windows);

        // Read any icon that is not cached yet, including the failures, so a missing one
        // is not retried every second.
        for item in &grouped {
            let known = icons.lock().map(|g| g.contains_key(&item.exe_path)).unwrap_or(true);
            if known {
                continue;
            }
            let icon = extract_icon(&item.exe_path).map(Arc::new);
            if let Ok(mut cache) = icons.lock() {
                cache.insert(item.exe_path.clone(), icon);
            }
        }

        if let Ok(mut slot) = items.lock() {
            *slot = grouped;
        }
        std::thread::sleep(POLL);
    }
}

/// Every top-level window a dock should show, in Z-order.
fn enumerate() -> Vec<DockWindow> {
    let mut raw: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut raw as *mut Vec<isize> as isize));
    }

    let own_process = unsafe { GetCurrentProcessId() };
    raw.into_iter().filter_map(|hwnd| describe(hwnd, own_process)).collect()
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    let out = unsafe { &mut *(data.0 as *mut Vec<isize>) };
    out.push(hwnd.0 as isize);
    true.into()
}

/// Decides whether a window belongs in the dock, and describes it if so.
///
/// The filter is four separate exclusions because each catches something different:
/// invisible windows, the hidden helper windows almost every application keeps, tool
/// windows, and the cloaked shells that a suspended UWP application leaves behind. Miss
/// the last one and the dock fills up with applications that are not running.
fn describe(hwnd: isize, own_process: u32) -> Option<DockWindow> {
    let handle = HWND(hwnd as *mut std::ffi::c_void);
    unsafe {
        if !IsWindowVisible(handle).as_bool() {
            return None;
        }
        // An owned window is a dialog or a palette belonging to another window.
        if GetWindow(handle, GW_OWNER).is_ok() {
            return None;
        }
        if GetWindowLongPtrW(handle, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }

        let mut cloaked: u32 = 0;
        let ok = DwmGetWindowAttribute(
            handle,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        if ok.is_ok() && cloaked != 0 {
            return None;
        }

        let mut process_id: u32 = 0;
        GetWindowThreadProcessId(handle, Some(&raw mut process_id));
        if process_id == 0 || process_id == own_process {
            return None;
        }

        let mut buffer = [0u16; 512];
        let len = GetWindowTextW(handle, &mut buffer) as usize;
        let title = String::from_utf16_lossy(&buffer[..len]);

        let exe_path = process_path(process_id)?;
        Some(DockWindow { hwnd, title, exe_path })
    }
}

fn process_path(process_id: u32) -> Option<String> {
    unsafe {
        // Limited information rather than full query: it is granted for processes at a
        // higher integrity level, where the full right is not, and the path is all that
        // is wanted.
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;

        let mut buffer = [0u16; MAX_PATH as usize];
        let mut len = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &raw mut len,
        );
        let _ = CloseHandle(handle);

        result.ok()?;
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

/// Reads an executable's icon and converts it to straight RGBA.
fn extract_icon(exe_path: &str) -> Option<Icon> {
    // `PrivateExtractIconsW` takes a fixed-size buffer rather than a pointer.
    let mut path = [0u16; MAX_PATH as usize];
    let wide: Vec<u16> = exe_path.encode_utf16().collect();
    if wide.is_empty() || wide.len() >= path.len() {
        return None;
    }
    path[..wide.len()].copy_from_slice(&wide);

    unsafe {
        let mut handles = [windows::Win32::UI::WindowsAndMessaging::HICON::default(); 1];
        let count = PrivateExtractIconsW(&path, 0, ICON_PX, ICON_PX, Some(&mut handles), None, 0);
        if count == 0 || handles[0].is_invalid() {
            return None;
        }
        let hicon = handles[0];
        let icon = icon_to_rgba(hicon);
        let _ = DestroyIcon(hicon);
        icon
    }
}

/// # Safety
/// `hicon` must be a live icon handle.
unsafe fn icon_to_rgba(hicon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<Icon> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(hicon, &raw mut info).ok()?;

        // Both bitmaps belong to us now, whatever happens next.
        let colour = info.hbmColor;
        let mask = info.hbmMask;
        let cleanup = || {
            if !colour.is_invalid() {
                let _ = DeleteObject(colour.into());
            }
            if !mask.is_invalid() {
                let _ = DeleteObject(mask.into());
            }
        };

        if colour.is_invalid() {
            cleanup();
            return None;
        }

        let mut bitmap = BITMAP::default();
        let read = GetObjectW(
            colour.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&raw mut bitmap).cast()),
        );
        if read == 0 || bitmap.bmWidth <= 0 || bitmap.bmHeight <= 0 {
            cleanup();
            return None;
        }

        let width = bitmap.bmWidth as u32;
        let height = bitmap.bmHeight as u32;
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bitmap.bmWidth,
                // Negative for a top-down image; DIBs are bottom-up by default and the
                // icon would arrive upside down.
                biHeight: -bitmap.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bytes = vec![0u8; (width * height * 4) as usize];
        let screen = GetDC(None);
        let copied = GetDIBits(
            screen,
            colour,
            0,
            height,
            Some(bytes.as_mut_ptr().cast()),
            &raw mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        cleanup();

        if copied == 0 {
            return None;
        }

        // GDI hands back BGRA.
        let mut any_alpha = false;
        let (pixels, _) = bytes.as_chunks_mut::<4>();
        for pixel in pixels {
            pixel.swap(0, 2);
            if pixel[3] != 0 {
                any_alpha = true;
            }
        }
        // Some older icons carry no alpha channel at all, and every pixel reads as fully
        // transparent. Treating those as opaque is better than drawing nothing.
        if !any_alpha {
            let (pixels, _) = bytes.as_chunks_mut::<4>();
            for pixel in pixels {
                pixel[3] = 0xFF;
            }
        }

        Some(Icon { width, height, rgba: bytes })
    }
}
