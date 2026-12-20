# Notchify

A notch and dock for Windows 11, written in Rust.

Most Windows laptops have no notch, and the ones that do leave the space unused. Notchify
puts a panel there: a clock while you ignore it, and media controls, synced lyrics,
system readouts, a focus timer and clipboard history when you reach for it.

MIT licensed. Built to stay light and stay out of the way, so it favours a small idle
footprint over breadth of configuration.

## Features

**Working today**

- Transparent, always-on-top overlay with acrylic blur, absent from the taskbar and Alt-Tab
- Expands on hover with spring animation, collapses when the cursor leaves
- Clock when idle; clock and date when nothing is playing
- Media controls for any app that registers a Windows media session, including Spotify and
  the browsers: title, artist, album art, elapsed and total time, a progress bar that seeks
  on click, and previous / play-pause / next
- The panel tints itself from the cover's dominant colour
- Time-synced lyrics from [LRCLIB](https://lrclib.net), with the current line lit and its
  neighbours dimmed, and a CJK fallback font so non-Latin lyrics render
- Battery, network and volume readouts; scroll over the notch to change the volume,
  middle-click to mute
- Pomodoro and stopwatch, with the remaining time in the collapsed pill
- Clipboard history as a second panel view, click an entry to put it back
- Follows the primary display or the one the cursor is on, and survives a scale change
- Screen-region text capture: drag a rectangle, and the text in it goes on the clipboard,
  using the OCR engine Windows already ships
- A magnifying dock at the bottom of the primary display, showing running applications
  grouped by process, revealed by moving the cursor to the bottom edge
- Settings window, a global hotkey, a pin to hold the panel open, and a tray menu

**Planned**

[ROADMAP.md](ROADMAP.md) has the full list with the Windows API each feature needs. The
dock does not yet pin applications, hide the Windows taskbar or show live window previews.
After those, notifications in the notch.

Out of scope: the AI assistant, finance tracking, prayer times, phone transfer, offline
translation, and GPU-rendered glass effects. The last of those runs against the reason for
choosing egui.

## Controls

| Action | Where |
|---|---|
| Expand the panel | Move the cursor to the top centre of the display |
| Hold it open | The pin, the tray's **Keep open**, or the hotkey (`Alt+Space` by default) |
| Change the volume | Scroll over the notch |
| Mute | Middle-click over the notch |
| Seek | Click along the progress bar |
| Start or pause the timer | Click the ring in the panel header |
| Skip the timer phase, or reset it when stopped | Right-click the ring |
| Switch between media and clipboard | The icon beside the pin, or scroll sideways over the notch |
| Previous or next track | Drag sideways across the middle of the panel |
| Put a clipboard entry back | Click it |
| Show the dock | Move the cursor to the bottom edge of the screen |
| Focus an application | Click its dock icon |
| Capture text from the screen | `Ctrl+Alt+O` by default, then drag a rectangle; Escape cancels |

## Configuration

Settings live in `%APPDATA%\Notchify\config.json`, written on first run, and the settings
window in the tray menu edits the same file. Panel size, hover margins, clock format,
monitor choice, both hotkeys, timer lengths, clipboard depth, the acrylic tint and the lyric
and album-art toggles are all there. Changes made in the window apply at once.

A missing or malformed file falls back to defaults rather than refusing to start, and
values outside a usable range are clamped, so an edit cannot leave the panel unreachable.
An unparseable hotkey disables the hotkey rather than blocking startup.

## Design decisions

**egui, not Slint or Tauri.** A notch needs window transparency. Slint has an open bug
([#13572](https://github.com/slint-ui/slint/issues/13572)) where transparent windows render
black on Skia/DX12, its default renderer on Windows. egui documents `with_transparent`,
`with_always_on_top` and `with_decorations`, and exposes the raw window handle that acrylic
requires. Tauri would make the glass trivial at the cost of a WebView2 process, roughly
80–120 MB against egui's 15–30.

**Blur is the compositor's job.** `SetWindowCompositionAttribute` with
`ACCENT_ENABLE_ACRYLICBLURBEHIND` applies acrylic to any HWND, so none of it is drawn by
hand. The entry point is resolved at run time rather than linked, so a Windows build
without it degrades to a translucent panel instead of failing to start.

**The window never resizes.** It stays at its full expanded size for the whole session, and
`SetWindowRgn` clips it to the animated outline. Nothing is resized mid-animation, clicks
outside the shape reach whatever is behind, and the blur is clipped to the panel rather
than covering a large transparent rectangle.

**Hover comes from the global cursor position.** A region-clipped window receives no mouse
messages outside its shape, so egui cannot see a cursor that is merely approaching.
Polling `GetCursorPos` is what lets the panel react before the cursor arrives, with
separate enter and leave margins so it does not chatter on its own boundary.

**Springs, not linear tweens.** egui animates linearly, which looks mechanical for a panel
that expands or an icon that swells under the cursor. `src/anim.rs` is a critically-damped
spring integrated in fixed 4 ms substeps, so motion keeps its character when the frame rate
changes, and a spring can be retargeted mid-flight while the cursor is still moving.

**WinRT calls run off the UI thread.** `TryGetMediaPropertiesAsync` blocks for tens of
milliseconds when a player is slow to answer. A worker thread owns the session objects and
publishes immutable snapshots; playback position is corrected by `LastUpdatedTime` and
extrapolated between polls, so the lyric highlight tracks the song instead of stepping once
a second.

## Building

Needs a Rust toolchain. `.cargo/config.toml` pins the `x86_64-pc-windows-gnu` target,
because releases are cross-compiled from Linux. Building on Windows with the default MSVC
toolchain therefore means naming the target explicitly:

```
cargo run --release --target x86_64-pc-windows-msvc
```

That needs the Visual Studio Build Tools with the Desktop development with C++ workload
for the linker.

Cross-compiling from Linux, which is how releases are built:

```
sudo apt install gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --release
```

The spring, the LRC parser, the notch geometry, the config and the text helpers carry no
Windows dependency, so their tests run on any host:

```
cargo test --target x86_64-unknown-linux-gnu
```

## Licence

MIT. See [LICENSE](LICENSE).

Not affiliated with any other notch or dock application for Windows, and contains no code
from one.
