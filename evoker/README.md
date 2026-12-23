# Evoker

A notch and dock overlay for Windows 11. A panel hangs from the top edge of the screen
and expands when the cursor comes near; a dock rises from the bottom edge.

Built with Electron. The look is an original treatment in the spirit of Persona 3
Reload: electric blue on near-black, hard diagonals, condensed italic capitals, and
transitions that open faster than they close. No game assets are used.

## Install

Download `Evoker-0.1.0-win-x64.exe` from the releases page and run it. It is portable:
nothing is installed, and settings live in `%APPDATA%\Evoker\evoker.json`. Deleting
that file is a full reset.

Windows SmartScreen will warn about an unsigned binary. Choose **More info**, then
**Run anyway**, or build it yourself with the steps below.

## What it does

Hover the notch to open it. Six pages down the left rail:

| Page | What is on it |
| --- | --- |
| Home | Clock, now playing, next task, weather, water goal, moon phase |
| Music | Transport, position, and a record or cassette that turns while something plays |
| Focus | Countdown, Pomodoro with its own cycle, stopwatch |
| Daily | Tasks, calendar, clipboard history, file shelf |
| Stage | Snap a named window into a region, or tile up to four at once |
| Control | Brightness, volume, and shortcuts to the settings Windows buries |
| Ask | A question answered by your own API key |

A track change raises a one-line peek that falls back by itself. Dropping files on the
panel puts them on the shelf. The dock sits off screen until the cursor reaches the
bottom edge, then lists what is running.

Between midnight and one the palette turns green over black.

Wide home adds a third column of widgets and broadens the panel to suit. The music art
switches between a record and a cassette whose spools wind as the track plays; click it,
or set it under Settings.

## Controls

| Action | How |
| --- | --- |
| Open the panel | Hover the notch, or click the tray icon |
| Keep it open | Click it; the close button on the right releases it |
| Raise the dock | Move the cursor to the bottom edge of the screen |
| Add to the shelf | Drop files anywhere on the open panel |
| Copy from history | Daily, then Clipboard, then click an entry |
| Arrange a window | Stage, pick a window, then pick a layout |
| Quit | Tray icon, or Settings, then Quit |

## Configuration

Everything is in Settings, reached by the gear. Accent colour, 24 hour clock, seconds,
Pomodoro lengths, water goal, whether the dock shows, the wide home layout, the music
art style, and quiet mode, which suppresses the peek.

Weather needs a city, looked up through Open-Meteo; only the place name is sent, and no
account is required. Prayer times come from the Aladhan API and need a city and country.
Ask needs your own key for Anthropic, OpenAI, OpenRouter or Gemini. The key is stored in
your settings file and sent to that provider and nowhere else.

## Building

```
npm install
npm start                       # run it
npm run dist                    # portable exe into dist/
```

Cross-building the Windows binary from Linux works; `electron-builder` fetches the
Windows Electron archive itself.

## How it works

The overlay is one transparent, frameless, always-on-top window per edge, created at
full size and never resized. Expanding is a CSS transform, so nothing reflows
mid-animation and the compositor does the work.

That leaves a window far larger than the visible panel, which would swallow clicks
meant for the desktop. `setIgnoreMouseEvents(true, { forward: true })` passes those
clicks through while still delivering mouse-move events. The renderer therefore knows
where the cursor is even while it is transparent to it, and asks to become solid only
while the pointer is over something drawn. There is no cursor polling loop.

Windows exposes none of the system state Electron would need: no media session, no
volume, no brightness. Rather than a native addon, which would mean a build toolchain on
every machine, one long-lived PowerShell process writes a JSON line a second over
stdout. Off Windows it emits a demo feed instead, so the interface can be built and reviewed
without a Windows machine.

## Licence

MIT.
