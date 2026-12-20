//! Battery, network and volume on Windows: one polling thread, one command channel.
//!
//! Shaped like `media::win` deliberately. The audio endpoint is held across iterations
//! because re-walking `IMMDeviceEnumerator` four times a second to read one float is
//! wasteful, and it is re-acquired whenever a call against it fails, which is what
//! happens when the default device changes under us (headphones plugged in).

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use windows::Networking::Connectivity::{
    ConnectionProfile, NetworkConnectivityLevel, NetworkInformation,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use super::{battery_from_raw, step_volume, Battery, Network, NetworkKind, SystemCommand};
use super::{SystemState, Volume};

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

        let state = SystemState {
            battery: read_battery(),
            network: network.clone(),
            volume: volume.unwrap_or_default(),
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
