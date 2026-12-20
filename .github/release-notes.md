First build you can actually run. **Nothing here has been tested on real hardware** —
it was cross-compiled from Linux and has never been on screen. Treat it as a first
look, not a working app, and please report whatever breaks.

Windows 10/11, x86-64. Download the `.exe` and run it; there is no installer and
nothing is written outside the process.

## What works

- **The notch.** A transparent, always-on-top panel at the top centre of the primary
  monitor, with acrylic blur. No taskbar button and no Alt-Tab entry.
- **Expands on hover**, with spring animation rather than a linear tween. Clicks
  outside the panel's shape pass through to whatever is behind it.
- **Quiet clock** when collapsed, with a small dot when something is playing. The full
  clock and date show when there is no media.
- **Media controls** from Windows media sessions, so Spotify, browsers and anything
  else registering a session: title, artist, elapsed and total time, a progress bar,
  and previous / play-pause / next.
- **Time-synced lyrics** from [LRCLIB](https://lrclib.net), the current line lit with
  its neighbours dimmed.
- **Pin**, to hold the panel open while reading, from the panel or the tray.
- **Tray icon**, which is the only way to quit — there is no window to close.

## Not in this build

The dock, notifications, battery and Wi-Fi readouts, the hotkey, widgets and the quick
panel. See the README for the order those are coming in.

## Known rough edges

- Untested on hardware, so the shape, placement and hit-testing may all be wrong.
- Only the primary monitor, and the panel does not follow a DPI change until restart.
- Lyrics are Latin-script only for now; the panel loads Segoe UI, which has no CJK
  coverage, so Japanese and Chinese lyrics will show as boxes.
- No settings, and no persistence — it starts collapsed and unpinned every time.
