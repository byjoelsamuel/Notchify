# Evoker

A menu bar and notch overlay for Windows 11, built with Electron. Dark glass over the
wallpaper, electric blue, and transitions that open faster than they close. The look
takes its palette and its motion from Persona 3 Reload; no game assets are used.

## Install

Download `Evoker-0.5.0-win-x64.exe` from the releases page and run it. Nothing is
installed; settings live in `%APPDATA%\Evoker\evoker.json`, and deleting it resets
everything. SmartScreen warns about an unsigned binary: choose **More info**, then
**Run anyway**, or build it yourself below.

## What it does

Hover the notch to open it, then page through with the arrows, the dots, a horizontal
scroll, or the left and right keys:

| Page | What is on it |
| --- | --- |
| Home | Clock, now playing, next task, weather, water goal, moon phase |
| Music | Transport, position, and a record or cassette that turns while something plays |
| Focus | Countdown, Pomodoro with its own cycle, stopwatch |
| Daily | Tasks, calendar, clipboard history, file shelf |
| Stage | Snap a named window into a region, or tile up to four at once |
| Control | Brightness, volume, and shortcuts to the settings Windows buries |
| Ask | A question answered by your own API key |
| Settings | Everything configurable, reached by the gear |

A track change raises a one-line peek that falls back by itself. Dropping files on the
panel puts them on the shelf.

Between midnight and one the palette turns green over black.

With the bar on, the notch keeps only what it has no room for, the track that is
playing; the clock and battery are not repeated. Wide home adds a third column and
broadens the panel to suit. The music art switches between a record and a cassette
whose spools wind as the track plays; click it, or set it under Settings.

## Controls

Hover the notch to open it; click to keep it open, Escape to release. Page with the
arrow keys, the dots, the side arrows, or a sideways scroll. Dropping files on the open panel puts them on the
shelf. Quit from the tray or Settings.

## Configuration

Everything is in Settings, reached by the gear. Accent colour, 24 hour clock, seconds,
Pomodoro lengths, water goal, the menu bar and its finish, the wide home layout, the
music art, and quiet mode, which suppresses the peek.

Weather needs a city, looked up through Open-Meteo; only the place name is sent. Prayer
times come from the Aladhan API. Neither needs an account. Ask needs your own key for
Anthropic, OpenAI, OpenRouter or Gemini, kept in your settings file and sent to that
provider alone.

## Building

```
npm install
npm start                       # run it
npm run dist                    # portable exe into dist/
```

## How it works

The menu bar and notch are transparent, frameless, always-on-top windows. The notch is
created at full size and never resized, so expanding is a CSS transform: nothing
reflows mid-animation. The bar is only as tall as its strip until a popover needs room
below it.

The glass is tinted and lit rather than genuinely blurred. `backdrop-filter` composites
only within its own window, and the wallpaper behind a transparent Electron window is
not part of that; real blur would mean the Windows acrylic material, which fills a whole
window and so cannot be confined to a rounded panel inside a larger transparent one.

That leaves a window far larger than the visible panel, which would swallow clicks
meant for the desktop. `setIgnoreMouseEvents(true, { forward: true })` passes those
clicks through while still delivering mouse-move events. The renderer therefore knows
where the cursor is even while it is transparent to it, and asks to become solid only
while the pointer is over something drawn. There is no cursor polling loop.

Windows exposes none of the system state Electron needs: no media session, no volume,
no brightness. Rather than a native addon, which would mean a build toolchain on every
machine, one long-lived PowerShell process writes a JSON line a second over stdout. Off
Windows it emits a demo feed, so the interface can be reviewed without a Windows machine.

## Licence

MIT.
