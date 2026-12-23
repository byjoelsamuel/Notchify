# Notchify

A notch and dock for Windows 11, written in Rust.

Most Windows laptops have no notch, and the ones that do leave the space empty. Notchify
puts a panel there. It shows a clock while you ignore it, and media controls, lyrics,
system readouts, a timer and your clipboard history when you reach for it. A magnifying
dock sits at the bottom of the screen.

It is built to stay out of the way: a single 6.4 MB executable with no installer, no
background service and no telemetry, idling at two frames a second when nothing moves.

## Install

Download the `.exe` from [Releases](https://github.com/byjoelsamuel/Notchify/releases) and
run it. Windows 10 and 11, x86-64. Nothing to install and nothing to uninstall: delete the
file when you are done with it.

The binary is unsigned, so SmartScreen will warn on first run. There is no window and no
taskbar button by design: look at the top centre of your screen, and use the tray icon to
quit. The only thing it writes is `%APPDATA%\Notchify\config.json`.

## What it does

**The panel.** Transparent and always on top, absent from the taskbar and Alt-Tab, with
acrylic blur. It expands on hover and collapses when the cursor leaves. Clicks outside its
shape pass through to whatever is behind.

**Glass.** The panel, the dock and the launcher are drawn as one material: continuous
squircle corners rather than circular ones, a specular rim brightest along the top edge
where light would land, and the desktop behind bent inward at that rim. The refraction is
real — the pixels behind the panel are captured as it opens and displaced through the
edge — rather than a picture of a blur.

**Media.** Anything that registers a Windows media session, so Spotify, the browsers and
most players: title, artist, album art, progress and transport controls. Click the bar to
seek. The panel tints itself from the cover.

**Lyrics.** Time-synced, from [LRCLIB](https://lrclib.net), with the current line lit and
its neighbours dimmed. Japanese, Chinese and Korean render through the
fonts Windows already ships, chained on behind Segoe UI.

**System.** Battery, network and volume in the panel header, with processor and memory
load on the idle face. Scroll over the notch to change the volume.

**Privacy.** A coloured dot whenever the microphone or camera is in use, on the collapsed
pill as well as the expanded panel, read from the same consent store the shell's own
indicator uses. Amber for the microphone, red for the camera.

**Timer.** Pomodoro or stopwatch, with the remaining time in the collapsed pill so you can
see it without hovering.

**Clipboard.** The last entries you copied, as a second panel view. Click one to put it
back.

**Text capture.** Drag a rectangle over anything on screen and the text in it goes on your
clipboard, using the OCR engine Windows already ships.

**Launcher.** `Ctrl+Alt+Space`, or the magnifier in the panel, opens a search box over
the middle of the screen. Type part of an application's name and press Enter. Matching is
by subsequence, so "vsc" finds Visual Studio Code, with letters that start a word counting
for more than letters in the middle. The index is the Start Menu, read once in the
background at startup.

**The dock.** Running applications grouped by process, magnifying under the cursor,
revealed by moving the cursor to the bottom edge of the screen. Click an icon to bring that
window forward. Right-click to pin an application so it stays in the dock whether or not it
is running, drag a pinned icon to reorder, and click a pinned icon with nothing open to
start it. The dock follows the same monitor preference as the notch.

Not yet: live window previews, hiding the Windows taskbar,
weather, Bluetooth device battery, and notifications in the notch. [ROADMAP.md](ROADMAP.md) has the full list with the Windows API
each one needs.

## Controls

| Action | How |
|---|---|
| Expand the panel | Cursor to the top centre of the screen |
| Hold it open | The pin, the tray's **Keep open**, or `Alt+Space` |
| Change the volume | Scroll over the notch |
| Mute | Middle-click over the notch |
| Seek | Click along the progress bar |
| Previous or next track | Drag sideways across the middle of the panel |
| Start or pause the timer | Click the ring in the panel header |
| Skip the phase, or reset when stopped | Right-click the ring |
| Media or clipboard view | The icon beside the pin, or scroll sideways |
| Put a clipboard entry back | Click it |
| Show the dock | Cursor to the bottom edge of the screen |
| Focus an application | Click its dock icon |
| Pin or unpin an application | Right-click its dock icon |
| Reorder pinned applications | Drag a pinned dock icon sideways |
| Capture text | `Ctrl+Alt+O`, then drag a rectangle. Escape cancels |
| Launch an application | `Ctrl+Alt+Space`, or the magnifier. Arrows and Enter; Escape cancels |
| Settings, quit | The tray menu |

## Configuration

Everything lives in `%APPDATA%\Notchify\config.json`, and the settings window in the tray
menu edits the same file. Changes apply as you make them.

Panel and dock sizing, hover margins, clock format, which monitor to use, all three hotkeys,
timer lengths, clipboard depth, the acrylic tint, and the lyric and album-art toggles.

A missing or malformed file falls back to defaults rather than refusing to start, values
outside a usable range are clamped, and an unparseable hotkey disables that hotkey. An edit
cannot leave the panel unreachable.

## Building

`rust-toolchain.toml` pins the compiler, the target and the components, so rustup installs
what is needed on the first cargo command.

The project targets `x86_64-pc-windows-gnu`, because releases are cross-compiled from
Linux. On Windows with the usual MSVC toolchain, name the target:

```
cargo run --release --target x86_64-pc-windows-msvc
```

That needs the Visual Studio Build Tools with the Desktop development with C++ workload for
the linker.

On Windows *without* an MSVC linker, build against the GNU toolchain end to end. Naming the
target is not enough on its own: build scripts and proc macros are compiled for the host
triple, so an MSVC-hosted toolchain still reaches for `link.exe` and fails on the first
dependency. Select the toolchain, not just the target, and put mingw-w64 on `PATH` for
`x86_64-w64-mingw32-gcc` and `dlltool`:

```
winget install -e --id BrechtSanders.WinLibs.POSIX.UCRT
cargo +stable-x86_64-pc-windows-gnu test
```

Cross-compiling from Linux instead:

```
sudo apt install gcc-mingw-w64-x86-64
cargo build --release
```

The geometry, the LRC parser, the spring, the timer, the clipboard ring, the dock layout
and the config all carry no Windows dependency, so their tests run on any host:

```
cargo test --target x86_64-unknown-linux-gnu
```

## How it works

A few decisions worth knowing before reading the source.

**The window never resizes.** It stays at its full expanded size all session and
`SetWindowRgn` clips it to the animated outline. Nothing is resized mid-animation, the blur
is clipped to the panel, and clicks outside the shape reach whatever is behind. The dock is
built the same way.

**Blur is the compositor's job.** `SetWindowCompositionAttribute` with
`ACCENT_ENABLE_ACRYLICBLURBEHIND` applies acrylic to any window, so none of it is drawn by
hand. The entry point is resolved at run time rather than linked, so a Windows build without
it degrades to a translucent panel instead of failing to start.

**Hover comes from the global cursor position.** A region-clipped window receives no mouse
messages outside its shape, so polling `GetCursorPos` is what lets the panel react before
the cursor arrives. Separate enter and leave margins stop it chattering on its own boundary.

**Springs, not tweens.** `src/anim.rs` is a critically-damped spring integrated in fixed 4 ms
substeps, so motion keeps its character when the frame rate changes and can be retargeted
mid-flight while the cursor is still moving.

**WinRT runs off the UI thread.** Media sessions, the clipboard watcher, the window list and
the hotkey each own a worker thread and publish snapshots, because a slow player can block
`TryGetMediaPropertiesAsync` for tens of milliseconds. Playback position is corrected by
`LastUpdatedTime` and extrapolated between polls, so the lyric highlight tracks the song
rather than stepping once a second.

**egui, not Tauri.** A notch is mostly one transparent window with a handful of custom
shapes on it, redrawn only when something moves. Tauri would make the glass trivial, at the
cost of shipping a WebView2 process to draw a clock: roughly 80 to 120 MB resident against
egui's 15 to 30, which is the wrong trade for something meant to idle all day.

## Licence

MIT. See [LICENSE](LICENSE).

Not affiliated with any other notch or dock application for Windows, and contains no code
from one.
