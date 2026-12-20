# Notchify

A notch and dock for Windows 11, written in Rust.

Most Windows laptops have no notch, and the ones that do leave the space unused. Notchify
puts a panel there: a clock while you ignore it, and media controls, synced lyrics and
system readouts when you reach for it.

MIT licensed. Built to stay light and stay out of the way, so it favours a small idle
footprint over breadth of configuration.

## Features

**Working today**

- Transparent, always-on-top overlay with acrylic blur, absent from the taskbar and Alt-Tab
- Expands on hover with spring animation, collapses when the cursor leaves
- Clock when idle; clock and date when nothing is playing
- Media controls for any app that registers a Windows media session, including Spotify and
  the browsers: title, artist, elapsed and total time, a progress bar, and
  previous / play-pause / next
- Time-synced lyrics from [LRCLIB](https://lrclib.net), with the current line lit and its
  neighbours dimmed
- Pin, to hold the panel open
- Tray menu

**Planned**

[ROADMAP.md](ROADMAP.md) has the full list with the Windows API each feature needs. The
next few are album art with a colour tint taken from the artwork, seeking by clicking the
progress bar, battery and Wi-Fi readouts, and the dock.

Out of scope: the AI assistant, finance tracking, prayer times, phone transfer, offline
translation, and GPU-rendered glass effects. The last of those runs against the reason for
choosing egui.

## Configuration

Settings live in `%APPDATA%\Notchify\config.json`, written on first run. Panel size, hover
margins, clock format, the acrylic tint and the lyric and album-art toggles are all set
there. A missing or malformed file falls back to defaults rather than refusing to start,
and values outside a usable range are clamped, so an edit cannot leave the panel
unreachable.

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

Needs a Rust toolchain. `.cargo/config.toml` targets `x86_64-pc-windows-gnu`, so on
Windows:

```
cargo run --release
```

It also cross-compiles from Linux, which is how releases are built:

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
