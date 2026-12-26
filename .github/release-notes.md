Windows 10/11, x86-64. Download an `.exe` and run it. Neither has an installer, and
neither writes anything outside its own settings file. Both are unsigned, so SmartScreen
warns on first run: choose **More info**, then **Run anyway**.

Two builds, two different takes on the same idea. Pick one.

## Evoker

`Evoker-*-win-x64.exe` — the Electron build. Settings live in `%APPDATA%\Evoker`.

A menu bar runs across the top edge with the notch sitting in the middle of it, the way
a MacBook has it. The panel expands when the cursor comes near; page through it with the
arrow keys, the dots, the side arrows, or a sideways scroll:

| Page | What is on it |
| --- | --- |
| Home | Clock, now playing, next task, weather, water goal, moon phase |
| Music | Transport, position, and a record or cassette that turns while something plays |
| Focus | Countdown, Pomodoro with its own cycle, stopwatch |
| Daily | Tasks, calendar, clipboard history, file shelf |
| Stage | Snap a named window into a region, or tile up to four at once |
| Ask | A question answered by your own API key |
| Settings | Everything configurable, reached by the gear |

The bar's left half names the focused application and gives two menus that act on it:
**Window** to raise any of its windows, **Arrange** to snap it to one of thirteen
regions. The right half holds status items, each opening a popover: what is playing,
the network, the battery, Control Centre with brightness, volume and two toggles, and a
clock with a calendar and your open tasks. Tinted or clear, under Settings.

With the bar on, the notch keeps only the track that is playing; the clock and battery
are not repeated an inch away. Between midnight and one the palette turns green over
black.

## Notchify

`notchify-*-x86_64-windows.exe` — the Rust build, and the smaller of the two. A notch
that shows what is playing, with lyrics, battery and a timer. Settings live beside the
executable.

## Changed in this build

The dock and the desktop widgets are gone; the menu bar and the notch are the whole of
the app now.

Packaged applications are named properly. They all run under one host process, so the
bar used to label half a machine's windows `ApplicationFrameHost`; it now takes the
name from the window title for those, and no longer lists Evoker's own windows.

Battery is read through the power status API rather than `Win32_Battery`, which plenty
of laptop firmware leaves empty, so a machine with a battery could read `AC`.

The glass is more opaque. The previous value looked right over a dark desktop and went
to soup over a bright one.

## Known limits

- Neither build is signed.
- Evoker cannot seek within a track: Windows exposes the position but not a way to set
  it, so the bar reads rather than writes.
- Evoker takes focus when clicked, which is what lets its text fields accept input.
  Hovering it does not.
- Stage and Arrange cannot move every window. Some, mostly elevated ones, refuse a
  resize from an ordinary process, and the panel says so when that happens.
- Volume is sent as media-key steps, since Windows exposes no readable master level
  without COM, so the Control Centre slider nudges rather than sets.

The glass is tinted and lit rather than genuinely blurred: `backdrop-filter` composites
only within its own window, and the wallpaper behind a transparent window is not part
of that.
