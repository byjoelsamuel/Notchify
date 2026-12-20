# Notchify

A notch for Windows 11, written in Rust.

Windows laptops mostly don't have a notch, and the ones that do treat it as dead space.
Notchify puts a small panel where a notch would sit: a quiet clock most of the time, and
media controls, synced lyrics and notifications when you reach for it. It comes with a
macOS-style dock.

Free and open source, MIT licensed. Built for one laptop — mine — so it optimises for
being light and staying out of the way rather than for configurability.

## Why it exists

[Aya Notch](https://ayasa.id/notch/) is excellent and does all of this already. It is also
closed source and charges for most of what I want. [V-Notch](https://github.com/w0otdev/V-Notch)
is open source (Apache-2.0) but is C# and stops at the notch itself. Notchify is a
clean-room take: Aya's feature set, V-Notch's openness, in Rust.

## Status

Early. The foundations are tested; the app around them is being built. Nothing here is
released yet.

| | |
|---|---|
| ✅ | Spring animation, LRC parsing — both tested |
| 🚧 | Notch shell: transparent always-on-top overlay with acrylic |
| 🚧 | Dock |
| ⬜ | Everything below |

## Planned features

Ordered roughly by how much they earn their place.

**Notch**
- Expands on hover or click, collapses when you click away
- Quiet clock when idle
- Media controls driven by Windows media sessions, so Spotify, browsers and anything else that registers a session
- Time-synced lyrics from [LRCLIB](https://lrclib.net), with the current line lit brighter than its neighbours
- Windows notifications routed into the notch, with a quiet mode
- Battery, Wi-Fi, volume at a glance
- Tray menu and a pin hotkey

**Dock**
- Hover magnification
- Running-app dots and window previews
- Several windows of one app grouped into one popup
- Pin and reorder favourites
- Optionally auto-hide the Windows taskbar, restored on exit

**Later**
- Desktop widgets (clock, weather, notes, music)
- Quick panel for Wi-Fi, Bluetooth, brightness, volume
- Top bar beside the notch
- Screenshots, clipboard history, pomodoro, colour picker

Deliberately not planned: the AI assistant, finance tracking, prayer times and phone
transfer. They're good features, they're just not ones I'd use.

## Design decisions

**egui, not Slint or Tauri.** A notch is nothing without window transparency. Slint has an
open bug ([#13572](https://github.com/slint-ui/slint/issues/13572)) where transparent
windows render black on Skia/DX12, which is its default renderer on Windows. egui
documents `with_transparent`, `with_always_on_top`, `with_decorations` and
`with_mouse_passthrough`, and exposes the raw window handle — needed for acrylic. Tauri
would make the glass look trivial but costs a WebView2 process, around 80–120 MB against
egui's 15–30.

**Blur is the compositor's job.** `SetWindowCompositionAttribute` with
`ACCENT_ENABLE_ACRYLICBLURBEHIND` applies acrylic to any HWND, so none of it is drawn by
hand.

**Springs, not linear tweens.** egui animates linearly, which looks mechanical for a panel
that expands or an icon that swells under the cursor. `src/anim.rs` is a critically-damped
spring integrated in fixed 4 ms substeps, so motion doesn't change character with frame
rate, and a spring can be retargeted mid-flight — which matters, because the cursor keeps
moving while the animation runs.

## Building

Needs a Rust toolchain and Windows 10/11.

```
cargo run --release
```

## Licence

MIT. See [LICENSE](LICENSE).

Not affiliated with Aya Notch or V-Notch. No code was taken from either; Aya is closed
source and V-Notch is C#.
