Windows 10/11, x86-64. Download an `.exe` and run it. Neither has an installer, and
neither writes anything outside its own settings file. Both are unsigned, so SmartScreen
warns on first run: choose **More info**, then **Run anyway**.

Two builds, two different takes on the same idea. Pick one.

## Evoker

`Evoker-*-win-x64.exe` — the Electron build. Settings live in `%APPDATA%\Evoker`.

A panel hangs from the top edge and expands when the cursor comes near; a dock rises
from the bottom edge. Page through it with the arrow keys, the dots, the side arrows,
or a sideways scroll:

| Page | What is on it |
| --- | --- |
| Home | Clock, now playing, next task, weather, water goal, moon phase |
| Music | Transport, position, and a record or cassette that turns while something plays |
| Focus | Countdown, Pomodoro with its own cycle, stopwatch |
| Daily | Tasks, calendar, clipboard history, file shelf |
| Stage | Snap a named window into a region, or tile up to four at once |
| Settings | Everything configurable, reached by the gear |
| Control | Brightness, volume, and shortcuts to the settings Windows buries |
| Ask | A question answered by your own API key |

A track change raises a one-line peek that falls back by itself. Dropping files on the
panel puts them on the shelf. Between midnight and one the palette turns green over
black. Wide home adds a third column of widgets, and the cassette's spools wind as the
track plays.

Weather uses Open-Meteo and prayer times use Aladhan; neither needs an account. Ask
needs your own key for Anthropic, OpenAI, OpenRouter or Gemini, stored in your settings
file and sent to that provider only.

The look is an original treatment in the spirit of Persona 3 Reload. No game assets are
used.

## Notchify

`notchify-*-x86_64-windows.exe` — the Rust build. Settings live in `%APPDATA%\Notchify`.

The original take: a smaller, lighter overlay drawn with egui. Acrylic blur, a spring on
hover, clicks passing through outside its shape, and a dock along the bottom. Media
controls with album art and synced lyrics, a Pomodoro and stopwatch, clipboard history,
a privacy indicator for camera and microphone use, a CPU and memory readout, screen
region OCR, and an application launcher on Ctrl+Alt+Space.

Roughly 6 MB against Evoker's 71 MB, at the cost of a smaller feature set and a plainer
interface.

## New in 0.4.0

A menu bar across the top edge, with the notch sitting in the middle of it rather than
on top of it. Its left half names the focused application and offers Window and Arrange
menus that act on it; its right half holds status items that open popovers, including a
Control Centre with brightness, volume and quick toggles. Tinted or clear, under
Settings.

With the bar on, the notch drops its clock, moon and battery instead of repeating what
is an inch away, and the Control page is gone: its sliders live in Control Centre now.
Cards are sized to their contents rather than stretched, and the panel is shorter.

## In 0.3.0

The interface is now dark glass: translucent slabs with a lit top edge and a soft
shadow, in place of the angular first draft. The palette and the motion are unchanged.

Navigation is paged rather than tabbed, and the incoming page enters from the side it
sits on, so the movement agrees with the dots.

Desktop widgets are new. A clock with battery, weather, a greeting, a calendar and your
open tasks, each its own window; drag one to move it and the position is remembered.
They sit on the wallpaper rather than above it, so an open window covers them. Turn
them on under Settings.

The dock is rebuilt around a dot-matrix clock, media controls, the day's arc and a
battery ring. Focus gains a block scale that sets the length while stopped and drains
while running.

## Known limits

- Neither build is signed.
- Evoker cannot seek within a track: Windows exposes the position but not a way to set
  it, so the bar reads rather than writes.
- Wi-Fi, Bluetooth and aeroplane mode open their Windows settings page. Windows does not
  let an ordinary program switch the radios.
- Evoker takes focus when clicked, which is what lets its text fields accept input.
  Hovering it does not.
- Stage cannot move every window. Some, mostly elevated ones, refuse a resize from an
  ordinary process, and the panel says so when that happens.

The glass is tinted and lit rather than genuinely blurred: `backdrop-filter` composites
only within its own window, and the wallpaper behind a transparent window is not part
of that.
