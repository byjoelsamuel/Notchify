Windows 10/11, x86-64. Download the `.exe` and run it. There is no installer, and the
only thing written outside the process is a settings file in `%APPDATA%\Notchify`.

The binary is unsigned, so SmartScreen will warn on first run.

## Glass

The panel, the dock and the launcher now share one material rather than each drawing its
own translucent rectangle.

- Continuous squircle corners, in the painted shape and in the window's own clip region
- A specular rim, brightest along the top edge and fading to nothing by the bottom
- The desktop behind the panel is captured as it opens and bent inward at the rim, so the
  edge carries a compressed view of what is behind the middle

The backdrop is captured once per open rather than every frame, so an idle overlay still
costs nothing. Anything moving behind the panel refracts the image from the moment it
opened.

## The notch

A transparent, always-on-top panel at the top centre of the display, with acrylic blur,
no taskbar button and no Alt-Tab entry. It expands on hover with a spring rather than a
linear tween, and clicks outside its shape pass through to whatever is behind.

- Clock when collapsed, with battery to the right and the timer to the left
- Clock and date when nothing is playing
- Follows the primary display or the one the cursor is on, and survives a scale change

## Media

- Controls for anything registering a Windows media session, including Spotify and the
  browsers: title, artist, album art, elapsed and total time, previous, play-pause, next
- Click the progress bar to seek, drag sideways across the panel to change track
- The panel tints itself from the cover's dominant colour
- Time-synced lyrics from [LRCLIB](https://lrclib.net), with a CJK fallback font

## System

- Battery, network and volume readouts, with processor and memory load on the idle face
- Scroll over the notch to change the volume, middle-click to mute
- A microphone and camera indicator, read from the shell's own consent store
- Pomodoro and stopwatch, with the remaining time in the collapsed pill
- Clipboard history as a second panel view, click an entry to put it back
- Screen-region text capture on `Ctrl+Alt+O`, using the OCR engine Windows ships

## The dock

Revealed by putting the cursor at the bottom edge of the screen.

- Running applications grouped by process, magnifying under the cursor
- Click an icon to raise that window
- Right-click to pin, so the application stays in the dock whether or not it is running;
  drag a pinned icon to reorder, and click a pinned icon with nothing open to start it
- Follows the same monitor preference as the notch

## Launcher

`Ctrl+Alt+Space`, or the magnifier in the panel, opens a search box over the middle of the
screen. Matching is by subsequence, so "vsc" finds Visual Studio Code. The index is the
Start Menu, read once in the background at startup.

## The dock

A magnifying dock at the bottom of the primary display, above the taskbar, revealed by
moving the cursor to the bottom edge. Running applications grouped by process, with a dot
under each and a count for those with several windows. Click an icon to bring it forward.

## Settings

A settings window in the tray menu, editing `%APPDATA%\Notchify\config.json`. Panel size,
hover margins, clock format, monitor choice, both hotkeys, timer lengths, clipboard depth,
dock sizing, the acrylic tint, and the lyric and album-art toggles. Changes apply at once.

A missing or malformed file falls back to defaults rather than refusing to start, and
values outside a usable range are clamped, so an edit cannot leave the panel unreachable.

## Not in this build

Pinned and reordered dock applications, live window previews, hiding the Windows taskbar,
notifications in the notch, the quick panel, the per-application audio mixer, and desktop
widgets. The dock always uses the primary display regardless of the monitor setting.

Out of scope entirely: the AI assistant, finance tracking, prayer times, phone transfer,
offline translation, and GPU-rendered glass effects.

## Controls

| Action | Where |
|---|---|
| Expand the panel | Move the cursor to the top centre of the display |
| Hold it open | The pin, the tray's **Keep open**, or `Alt+Space` |
| Change the volume | Scroll over the notch |
| Mute | Middle-click over the notch |
| Seek | Click along the progress bar |
| Previous or next track | Drag sideways across the middle of the panel |
| Start or pause the timer | Click the ring in the panel header |
| Skip the timer phase, or reset it when stopped | Right-click the ring |
| Switch between media and clipboard | The icon beside the pin, or scroll sideways |
| Show the dock | Move the cursor to the bottom edge of the screen |
| Capture text from the screen | `Ctrl+Alt+O`, then drag a rectangle |
| Quit | The tray menu |
