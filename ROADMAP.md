# Roadmap

Where Notchify goes after v0.1.0, drawn from what [V-Notch](https://github.com/w0otdev/V-Notch)
and [Aya Notch](https://ayasa.id/notch/) actually ship today.

## How this list was built, and a licensing note

The V-Notch features below come from its README, its usage table and the **names** of its
localisation keys — not from reading its C# or Rust. That matters: the Notchify README
claims a clean-room implementation, and reading another project's source to reimplement
its behaviour is exactly what that claim rules out. Everything here is "what the product
does", which is observable from the outside, not "how it does it".

V-Notch is Apache-2.0, which is permissive — its code *could* be used with attribution
and a NOTICE file. That is a decision to make deliberately rather than drift into. Keeping
clean-room costs re-derivation; taking the Apache route costs the "no code was taken"
line in the README. Either is fine; mixing them accidentally is not.

Two claims in the README are now out of date and have been corrected: V-Notch does not
"stop at the notch itself" — it has a Spotlight launcher, clipboard history, a file
shelf, translation and an audio mixer — and it is no longer pure C#, having moved hot
paths into a Rust native library under `rust/`.

## What the other two have

**V-Notch** (free, open source): Dynamic Island mode, media controls with album art and
seeking, synced lyrics over colour gradients, per-app audio mixer, file shelf with
drag-in/drag-out, gestures (swipe for tracks, scroll for views), clipboard history with
copy notifications, Spotlight launcher on `Alt+Space` with app/file search and a
calculator, Spotlight AI, offline translation, white noise, weather, network and battery
readouts, a Control Center, privacy indicators, a timer, a word clock, a "stay behind
windows" desktop layer, Liquid Glass rendered with D3D11, 10+ locales, settings
import/export, and a signed installer with an update channel.

**Aya Notch** (free tier plus Pro): the notch with music, timers, water tracking, prayer
times, tasks and files; a Focus timer with Pomodoro and stopwatch; a Control Center for
volume, brightness, Wi-Fi, Bluetooth, airplane mode and lock/sleep; notifications in the
notch; Ask Aya on your own API key. **Pro** covers the Dock, Quick Panel, top bar, Dock
modules, wallpapers, desktop widgets, the wide Home layout, Stage Manager, Standby
lyrics, screen capture, the Teleprompter, and moving lyrics in Kinetic/Poster/Stacked
styles. The Dock comes as a floating magnifying Dock or a taskbar style, and can hide the
Windows taskbar and restore it on exit.

## Nusa (the successor to Aya Notch)

Aya Notch has become **Nusa** at [nusalabs.app](https://nusalabs.app), currently 1.3.4.
Its feature list below is taken from its own published website — the free/Pro split is
stated there, which makes it the clearest statement of what the product does.

**Free:** the notch itself, music and lyrics, worldwide prayer times, Smart OCR, and a
day/agenda view.

**Pro** (one-time purchase, two PCs per key, works offline): Ask Nusa, Translate, quick
maths and currency conversion, Google Calendar, widgets and weather, and the Glass and
Floating window styles.

Mapped onto the tiers below: music, lyrics and the clock already exist in v0.1.0.
Widgets and the quick panel are Tier 3. The timer and clipboard are Tier 3 and cheap.
Smart OCR is new to this list and is a reasonable Tier 3 addition — Windows ships
`Windows.Media.Ocr`, so it is a screen-region capture plus one WinRT call, with no model
to bundle. Ask Nusa, Translate, Calendar and prayer times stay out, per the README.

### What is not on the table

Nusa and Aya are closed source and commercially licensed, so none of this comes from
decompiling them, and no code here is derived from reading their internals. Features,
behaviour and UI concepts are not copyrightable and reimplementing them independently is
fine; their compiled code, its structure and its assets are, and their licence terms
almost certainly forbid reverse engineering outright. Keeping to observable behaviour is
also what keeps the README's "no code was taken from either" accurate, which is the
project's actual protection.

The same goes for `rama2555/nusa`: it is the product's marketing site, carries no
application source, and has no LICENCE file — so its HTML, CSS and artwork are all
rights reserved. Useful as a specification, not as a source.

## Tier 1 — finish what v0.1.0 started

These make the existing notch good rather than merely working. All are small, and none
need a new subsystem. All are now done.

| Status | Feature | What it needs | Size |
|---|---|---|---|
| Done | **Album art** | GSMTC already exposes `Thumbnail` as an `IRandomAccessStreamReference`; decode with `image` and upload as an egui texture. Tints the panel from the art's dominant colour, which is most of what makes V-Notch's media view look good. | S |
| Done | **Seek by clicking the progress bar** | `TryChangePlaybackPositionAsync` on the session already in `media/win.rs`. | S |
| Done | **Volume** | Core Audio `IAudioEndpointVolume` for master. Scroll over the notch to change it, middle-click to mute. The per-app mixer (`IAudioSessionManager2`) is not done. | M |
| Done | **Battery and Wi-Fi** | `GetSystemPowerStatus` for battery; `NetworkInformation` for the SSID and signal. Both are a line of text in the collapsed pill. | S |
| Done | **Multi-monitor** | `EnumDisplayMonitors`, and follow the monitor the cursor is on, or a chosen one. Today the notch is pinned to the primary display and does not survive a DPI change without a restart. | M |
| Done | **Settings and persistence** | JSON in `%APPDATA%\Notchify`, rather than TOML beside the exe, so an install under Program Files stays writable. The settings window is a deferred egui viewport. | M |
| Done | **Hotkey** | `RegisterHotKey` on a thread with its own message loop, since eframe does not pass `WM_HOTKEY` on. | S |
| Done | **CJK text** | The panel loads Segoe UI, which has no CJK coverage, so Japanese and Chinese lyrics render as boxes. Add Yu Gothic / Microsoft YaHei as an egui fallback font. | S |

## Tier 2 — the dock

The one headline feature the README promised and v0.1.0 did not have. It is a second
always-on-top window reusing `platform::` wholesale, so most of the cost is in the
shell integration rather than the drawing. The window, the magnification, the
application list and pinning are done; previews and taskbar hiding are not.

| Status | Feature | What it needs | Size |
|---|---|---|---|
| Done | **Dock window** | A second eframe viewport, bottom-centred, same acrylic and region clipping. | M |
| Done | **Hover magnification** | The existing `Spring` per icon, targeted off cursor distance. `anim.rs` was written for this. | S |
| Done | **Running apps and icons** | `EnumWindows` filtered to real top-level windows, `GetWindowThreadProcessId` to group by process, `SHGetFileInfo` for the icon. | M |
| | **Window previews** | DWM thumbnails (`DwmRegisterThumbnail`) — the compositor renders the live preview, so there is no capture loop to pay for. | M |
| Done | **Pin and reorder** | Right-click an icon to pin or unpin it, drag a pinned icon to reorder. Pinned applications lead the row and stay there when nothing is open; clicking one that is not running starts it. Stored as paths in the config. | S |
| | **Hide the Windows taskbar** | `SHAppBarMessage` with `ABS_AUTOHIDE`, restored on exit. Register as an appbar so maximised windows do not cover the dock. | M |

## Tier 3 — the features worth stealing

Ordered by value for the effort, not by how impressive they sound.

| Status | Feature | What it needs | Size |
|---|---|---|---|
| | **Notifications in the notch** | `UserNotificationListener` with `RequestAccessAsync`. **Risk:** this API historically needs package identity, so an unpackaged exe may be refused — worth a spike before committing. Fallback is an MSIX package, which also gets you Store distribution. | L |
| | **Quick panel** | Wi-Fi, Bluetooth, brightness, volume. Brightness is WMI `WmiMonitorBrightnessMethods` on internal panels and DDC/CI on external ones; the rest is Core Audio and `Windows.Devices.Radios`. | L |
| Done | **Clipboard history** | `AddClipboardFormatListener` and `WM_CLIPBOARDUPDATE`, on a message-only window. In memory only; no disk history. | M |
| Done | **Pomodoro / focus timer** | Pure logic, no new Windows API. The best ratio on this list, as expected. | S |
| Done | **Gestures** | Swipe for tracks, scroll to switch views. Needs only the mouse events egui already delivers. | S |
| | **Desktop widgets** | Clock, weather, notes, music as separate always-on-top windows on the desktop layer (`WS_EX_NOACTIVATE`, pinned below maximised windows). | L |
| | **Spotlight launcher** | Enumerate Start Menu `.lnk` files, fuzzy match, plus an expression evaluator. A self-contained project that does not touch the notch. | L |
| | **File shelf** | Drag files onto the notch and back out. Needs OLE `IDropTarget` and `DoDragDrop`, which is the most awkward COM work on this list from Rust. | L |
| Done | **Screen-region OCR** | `Windows.Media.Ocr` is built into Windows, so there is no model to ship: capture a region with `BitBlt`, hand it to `OcrEngine`, copy the text out. Nusa gates this behind Pro; it is a couple of hundred lines here. | M |

## Tier 4 — deliberately not

The README already rules out the AI assistant, finance tracking, prayer times and phone
transfer. Three more worth ruling out explicitly, since both of the others ship them:

- **Liquid Glass / D3D11 refraction.** V-Notch wants a discrete GPU for this. It is
  directly against Notchify's reason for choosing egui — a 15–30 MB, low-idle overlay.
- **Offline translation.** A language model's worth of weights inside a notch.
- **Screen capture and teleprompter.** Unrelated to a notch; better as separate tools.

## Order

Done, in the order it was built:

1. **Settings persistence**, because everything after it needed a toggle.
2. **Album art and seeking**, the biggest visible gain for the least work.
3. **Battery, network, volume and CJK fonts**, a batch of small wins.
4. **Multi-monitor and live DPI**, which the monitor preference in the config file had
   been promising without doing.
5. **The settings window and the global hotkey.**
6. **The Pomodoro timer and the clipboard history.**

7. **Gestures**, cheap once the panel had a second view to swipe between.
8. **The dock**, in its first form: the window, the magnifying layout, the application
   list and click to focus.
9. **Screen-region OCR**, which turned out to be a BitBlt and one WinRT call.

Still to come:

10. **Pinned and reordered dock applications**, and making the dock honour the monitor
    preference instead of always sitting on the primary display.

Still to come:

11. **Finishing the dock**: live window previews via `DwmRegisterThumbnail`, and hiding
    the Windows taskbar with `SHAppBarMessage`.
12. **Notifications**, after a spike on whether `UserNotificationListener` works
    unpackaged.
13. **The quick panel**, the per-application audio mixer, and desktop widgets, in
    whatever order they turn out to matter.

## Sources

- [V-Notch](https://github.com/w0otdev/V-Notch) — README, usage table, locale key names
- [Aya Notch](https://ayasa.id/notch/) and its
  [Microsoft Store listing](https://apps.microsoft.com/detail/9nvmcg7kz5j2)
- [Nusa](https://nusalabs.app) — its own feature, Pro and changelog pages

| Privacy indicator | Done |

| System monitor | Done |

| Launcher | Done |
