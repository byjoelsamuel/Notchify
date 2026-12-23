//! Battery, network and volume on Windows: one polling thread, one command channel.
//!
//! Shaped like `media::win` deliberately. The audio endpoint is held across iterations
//! because re-walking `IMMDeviceEnumerator` four times a second to read one float is
//! wasteful, and it is re-acquired whenever a call against it fails, which is what
//! happens when the default device changes under us (headphones plugged in).

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use windows::core::{PCWSTR, PWSTR};
use windows::Networking::Connectivity::{
    ConnectionProfile, NetworkConnectivityLevel, NetworkInformation,
};
use windows::Win32::Foundation::{FILETIME, MAX_PATH};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

use super::{battery_from_raw, cpu_busy, session_live, step_volume, Battery, Load, Network};
use super::{NetworkKind, Privacy, SystemCommand, SystemState, Volume};

/// Slower than the media poll: none of these readouts change fast enough to be worth
/// four samples a second, and the network query in particular is not free.
const POLL: Duration = Duration::from_millis(1000);

/// How often the connection profile is re-read, in poll ticks. Battery and volume are
/// cheap; `GetInternetConnectionProfile` walks the stack, so it runs every fifth tick.
const NETWORK_EVERY: u32 = 5;

pub struct SystemBridge {
    latest: Arc<Mutex<Option<SystemState>>>,
    commands: mpsc::Sender<SystemCommand>,
}

impl SystemBridge {
    /// Starts the polling thread. Never fails: if any of the three sources is
    /// unavailable its field simply stays at its default and the UI omits the readout.
    pub fn spawn() -> Self {
        let latest = Arc::new(Mutex::new(None));
        let (tx, rx) = mpsc::channel();

        let shared = Arc::clone(&latest);
        std::thread::Builder::new()
            .name("notchify-system".into())
            .spawn(move || run(shared, rx))
            .ok();

        Self { latest, commands: tx }
    }

    pub fn latest(&self) -> Option<SystemState> {
        self.latest.lock().ok().and_then(|g| g.clone())
    }

    pub fn send(&self, cmd: SystemCommand) {
        let _ = self.commands.send(cmd);
    }
}

fn run(latest: Arc<Mutex<Option<SystemState>>>, commands: Receiver<SystemCommand>) {
    // MTA, because nothing on this thread pumps a message loop.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let mut endpoint = audio_endpoint();
    let mut network = Network::default();
    let mut tick: u32 = 0;
    // The processor counters are cumulative, so the first tick only establishes a
    // baseline and the load stays at its previous value until there are two samples.
    let mut last_times: Option<(u64, u64)> = None;
    let mut last_cpu = 0.0_f32;

    loop {
        // Commands first, so a wheel turn is not a poll interval behind.
        loop {
            match commands.try_recv() {
                Ok(cmd) => {
                    if endpoint.is_none() {
                        endpoint = audio_endpoint();
                    }
                    if let Some(ref vol) = endpoint {
                        if apply_command(vol, cmd).is_err() {
                            // Almost always a device change; drop it and re-acquire on
                            // the next command or poll.
                            endpoint = None;
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                // The UI is gone.
                Err(TryRecvError::Disconnected) => return,
            }
        }

        if endpoint.is_none() {
            endpoint = audio_endpoint();
        }
        let volume = endpoint.as_ref().and_then(read_volume);
        if volume.is_none() {
            endpoint = None;
        }

        if tick.is_multiple_of(NETWORK_EVERY) {
            network = read_network();
        }
        tick = tick.wrapping_add(1);

        // Cumulative counters, so the busy share needs the previous sample to subtract.
        let times = read_cpu_times();
        let cpu = match (times, last_times) {
            (Some(now), Some(before)) => {
                cpu_busy(now.0.wrapping_sub(before.0), now.1.wrapping_sub(before.1))
                    .unwrap_or(last_cpu)
            }
            _ => last_cpu,
        };
        if times.is_some() {
            last_times = times;
        }
        last_cpu = cpu;

        let state = SystemState {
            battery: read_battery(),
            network: network.clone(),
            volume: volume.unwrap_or_default(),
            privacy: read_privacy(),
            load: Load { cpu, memory: read_memory_load() },
        };

        if let Ok(mut slot) = latest.lock() {
            *slot = Some(state);
        }

        std::thread::sleep(POLL);
    }
}

fn read_battery() -> Battery {
    let mut status = SYSTEM_POWER_STATUS::default();
    // Safety: the call fills a struct we own and borrow for the duration.
    let ok = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
    if !ok {
        return Battery::default();
    }
    battery_from_raw(status.ACLineStatus, status.BatteryFlag, status.BatteryLifePercent)
}

fn audio_endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

fn read_volume(vol: &IAudioEndpointVolume) -> Option<Volume> {
    unsafe {
        let level = vol.GetMasterVolumeLevelScalar().ok()?;
        let muted = vol.GetMute().ok()?.as_bool();
        Some(Volume { level: level.clamp(0.0, 1.0), muted })
    }
}

fn apply_command(vol: &IAudioEndpointVolume, cmd: SystemCommand) -> windows::core::Result<()> {
    unsafe {
        match cmd {
            SystemCommand::NudgeVolume(steps) => {
                let current = vol.GetMasterVolumeLevelScalar()?;
                let next = step_volume(current, steps);
                vol.SetMasterVolumeLevelScalar(next, std::ptr::null())?;
                // Scrolling up from silence should be audible, not silently louder.
                if next > 0.0 && vol.GetMute()?.as_bool() {
                    vol.SetMute(false, std::ptr::null())?;
                }
                Ok(())
            }
            SystemCommand::ToggleMute => {
                let muted = vol.GetMute()?.as_bool();
                vol.SetMute(!muted, std::ptr::null())
            }
        }
    }
}

fn read_network() -> Network {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        // No internet profile at all. There may still be a link, but nothing the
        // readout would usefully distinguish from being offline.
        return Network::default();
    };
    network_from_profile(&profile)
}

fn network_from_profile(profile: &ConnectionProfile) -> Network {
    let level = profile.GetNetworkConnectivityLevel().unwrap_or(NetworkConnectivityLevel::None);
    let online = level == NetworkConnectivityLevel::InternetAccess;

    let wlan = profile.IsWlanConnectionProfile().unwrap_or(false);
    let wwan = profile.IsWwanConnectionProfile().unwrap_or(false);
    let kind = if wlan {
        NetworkKind::WiFi
    } else if wwan {
        NetworkKind::Cellular
    } else if level == NetworkConnectivityLevel::None {
        NetworkKind::None
    } else {
        NetworkKind::Ethernet
    };

    // `GetSignalBars` returns a null reference on adapters that do not measure signal,
    // which surfaces here as an error rather than a None value.
    let bars = profile
        .GetSignalBars()
        .ok()
        .and_then(|r| r.Value().ok())
        .filter(|_| matches!(kind, NetworkKind::WiFi | NetworkKind::Cellular));

    let name = profile.ProfileName().map(|s| s.to_string_lossy()).unwrap_or_default();

    Network { kind, name, bars, online }
}

/// Idle and total processor ticks since boot.
///
/// `GetSystemTimes` reports kernel time inclusive of idle, so the total is kernel plus
/// user and the idle share is subtracted from it by the caller.
fn read_cpu_times() -> Option<(u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // Safety: three structs we own, borrowed for the duration of the call.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let as_u64 = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some((as_u64(idle), as_u64(kernel) + as_u64(user)))
}

/// Memory in use as a fraction of the total.
fn read_memory_load() -> f32 {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // Safety: dwLength is set as the API requires and the struct is ours.
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return 0.0;
    }
    (status.dwMemoryLoad as f32 / 100.0).clamp(0.0, 1.0)
}

/// Where Windows records which applications have used the microphone and the camera.
const CONSENT_STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

/// Whether the microphone or camera is in use, as the shell's own indicator decides it.
///
/// Both hives are consulted: packaged applications record under the user's hive and
/// desktop ones under the machine's, and either can be holding the device.
fn read_privacy() -> Privacy {
    Privacy { microphone: capability_in_use("microphone"), camera: capability_in_use("webcam") }
}

fn capability_in_use(capability: &str) -> bool {
    let path = format!("{CONSENT_STORE}\\{capability}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().any(|hive| subtree_in_use(hive, &path))
}

/// True when any application under this key, or under its NonPackaged child, holds the
/// device open.
fn subtree_in_use(hive: HKEY, path: &str) -> bool {
    let Some(key) = open_key(hive, path) else { return false };
    let mut live = false;

    for name in subkeys(key) {
        if name == "NonPackaged" {
            // Desktop applications are recorded one level deeper.
            if subtree_in_use(hive, &format!("{path}\\NonPackaged")) {
                live = true;
                break;
            }
            continue;
        }
        if let Some(app) = open_key(hive, &format!("{path}\\{name}")) {
            let start = read_u64(app, "LastUsedTimeStart").unwrap_or(0);
            let stop = read_u64(app, "LastUsedTimeStop").unwrap_or(0);
            // Safety: the key came from RegOpenKeyExW and is not used again.
            unsafe {
                let _ = RegCloseKey(app);
            }
            if session_live(start, stop) {
                live = true;
                break;
            }
        }
    }

    unsafe {
        let _ = RegCloseKey(key);
    }
    live
}

fn open_key(hive: HKEY, path: &str) -> Option<HKEY> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut key = HKEY::default();
    // Safety: the path is NUL-terminated and the output key is ours.
    let rc = unsafe { RegOpenKeyExW(hive, PCWSTR(wide.as_ptr()), None, KEY_READ, &raw mut key) };
    rc.is_ok().then_some(key)
}

/// The immediate child key names. Bounded, because the consent store is small and an
/// unbounded loop over a registry key is a hang waiting to happen.
fn subkeys(key: HKEY) -> Vec<String> {
    const MAX_SUBKEYS: u32 = 512;
    let mut names = Vec::new();
    for index in 0..MAX_SUBKEYS {
        let mut buffer = [0u16; MAX_PATH as usize];
        let mut len = buffer.len() as u32;
        // Safety: len is the capacity of the buffer and is updated to the length written.
        let rc = unsafe {
            RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(buffer.as_mut_ptr())),
                &raw mut len,
                None,
                None,
                None,
                None,
            )
        };
        if rc.is_err() {
            break;
        }
        names.push(String::from_utf16_lossy(&buffer[..len as usize]));
    }
    names
}

/// Reads a QWORD value, which is how the consent store stores its timestamps.
fn read_u64(key: HKEY, name: &str) -> Option<u64> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut value = 0u64;
    let mut size = std::mem::size_of::<u64>() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    // Safety: the buffer is exactly `size` bytes and both outputs are ours.
    let rc = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR(wide.as_ptr()),
            None,
            Some(&raw mut kind),
            Some(&raw mut value as *mut u8),
            Some(&raw mut size),
        )
    };
    rc.is_ok().then_some(value)
}
