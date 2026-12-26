'use strict';

const { BrowserWindow, screen } = require('electron');
const path = require('path');

/**
 * The overlay windows and their click-through behaviour.
 *
 * Both windows are created once at their largest size and never resized. The shape the
 * user sees is drawn by CSS inside a transparent window, so an expand is a transform
 * rather than a resize: nothing reflows mid-animation and the compositor does the work.
 *
 * The cost of that is a window much larger than the visible panel, which would swallow
 * every click in the empty space around it. The fix is setIgnoreMouseEvents with
 * forward: true, which passes clicks through to the desktop while still delivering
 * mouse-move events to the renderer. The renderer therefore knows where the cursor is
 * even while it is transparent to it, and asks to become solid only for the moments
 * the pointer is over something drawn. No polling loop, and no cursor timer running
 * sixty times a second behind an idle screen.
 */

const NOTCH_W = 1180;
const NOTCH_H = 560;
const DOCK_H = 190;

/**
 * The menu bar runs the full width of the screen with the notch sitting in the middle
 * of it, which is the arrangement a MacBook already has: the notch is not an object on
 * top of the bar, it is a part of it.
 *
 * Idle, the window is only as tall as the strip. A popover needs room to hang below,
 * so the window grows for as long as one is open. Resizing is safe here in a way it
 * would not be for the notch: the strip stays pinned at the top edge and nothing in it
 * moves, so there is no animation for a reflow to interrupt.
 */
const BAR_H = 28;
const BAR_OPEN_H = 540;

/**
 * forward: true is documented for Windows and macOS only. Elsewhere a click-through
 * window is simply deaf, so there would be no way to ever hover it; on those platforms
 * the overlay stays interactive, which is also what makes it testable off Windows.
 */
const CAN_FORWARD = process.platform === 'win32' || process.platform === 'darwin';

function overlayOptions(extra) {
  return {
    frame: false,
    transparent: true,
    resizable: false,
    movable: false,
    minimizable: false,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    hasShadow: false,
    /**
     * Focusable, despite being an overlay.
     *
     * The tempting alternative is focusable: false, so the panel can never take focus
     * from whatever is being typed in, flipped to true only while a text field is
     * open. Electron does not honour that flip on every platform — on X11 it is a
     * no-op for a skip-taskbar window, so the search and task fields would silently
     * refuse input. Click-through already means the window receives nothing at all
     * unless the pointer is over something drawn, so hovering the notch still cannot
     * disturb focus; only a deliberate click on it can, which is exactly when the
     * user wants it.
     */
    focusable: true,
    acceptFirstMouse: true,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: false,
      backgroundThrottling: false,
    },
    ...extra,
  };
}

class Overlays {
  constructor() {
    this.notch = null;
    this.dock = null;
    this.bar = null;
    this.solid = { notch: false, dock: false, bar: false };
    this.textFocus = false;
    this.barOpen = false;
    this.barWanted = true;
  }

  display() {
    return screen.getPrimaryDisplay();
  }

  create() {
    const d = this.display();
    const work = d.workArea;

    this.notch = new BrowserWindow(
      overlayOptions({
        x: Math.round(d.bounds.x + (d.bounds.width - NOTCH_W) / 2),
        y: d.bounds.y,
        width: NOTCH_W,
        height: NOTCH_H,
        show: false,
      })
    );
    this.notch.loadFile(path.join(__dirname, '..', 'renderer', 'notch.html'));
    this.notch.once('ready-to-show', () => this.notch.show());

    this.dock = new BrowserWindow(
      overlayOptions({
        x: work.x,
        y: work.y + work.height - DOCK_H,
        width: work.width,
        height: DOCK_H,
        show: false,
      })
    );
    this.dock.loadFile(path.join(__dirname, '..', 'renderer', 'dock.html'));
    this.dock.once('ready-to-show', () => this.dock.show());

    this.bar = new BrowserWindow(
      overlayOptions({
        x: d.bounds.x,
        y: d.bounds.y,
        width: d.bounds.width,
        height: BAR_H,
        show: false,
      })
    );
    this.bar.loadFile(path.join(__dirname, '..', 'renderer', 'menubar.html'));
    // ready-to-show lands after the setting has been applied, so it has to ask what
    // was wanted rather than showing unconditionally.
    this.bar.once('ready-to-show', () => {
      if (this.barWanted) this.bar.showInactive();
    });

    for (const w of [this.bar, this.notch, this.dock]) {
      // 'screen-saver' is the level that survives a full-screen video or game. Plain
      // alwaysOnTop sits below those, and the overlay would vanish exactly when a
      // now-playing readout is most wanted.
      w.setAlwaysOnTop(true, 'screen-saver');
      w.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true });
      if (CAN_FORWARD) w.setIgnoreMouseEvents(true, { forward: true });

      // Renderer errors are otherwise invisible: there is no window to open devtools
      // on, and a thrown module just leaves a panel that quietly stops updating.
      w.webContents.on('console-message', (...args) => {
        // Electron has changed this signature across versions; accept either shape.
        const detail = typeof args[1] === 'object' ? args[1] : { level: args[1], message: args[2], lineNumber: args[3], sourceId: args[4] };
        const level = typeof detail.level === 'string' ? detail.level : ['verbose', 'info', 'warning', 'error'][detail.level] || detail.level;
        if (level === 'error' || level === 'warning' || detail.level >= 2) {
          console.error(`[renderer] ${detail.sourceId || ''}:${detail.lineNumber || 0} ${detail.message}`);
        }
      });
    }

    screen.on('display-metrics-changed', () => this.reposition());
    screen.on('display-added', () => this.reposition());
    screen.on('display-removed', () => this.reposition());
  }

  /** A point on the display the notch is on, for anything that is per-monitor. */
  centre() {
    const d = this.display();
    return { x: d.bounds.x + Math.round(d.bounds.width / 2), y: d.bounds.y + 10 };
  }

  /**
   * Turned off, the bar is hidden rather than merely blanked.
   *
   * A window with nothing drawn in it is still a window: it keeps its place in the
   * hit-testing order and, on a platform that cannot forward mouse events, would go
   * on swallowing every hover along the top edge, including the notch's own.
   */
  setBarVisible(on) {
    this.barWanted = on;
    if (!this.bar || this.bar.isDestroyed()) return;
    if (on) {
      if (!this.bar.isVisible()) this.bar.showInactive();
    } else if (this.bar.isVisible()) {
      this.bar.hide();
    }
  }

  /** Grown while a popover hangs below the strip, shrunk back when it closes. */
  setBarOpen(open) {
    if (!this.bar || this.bar.isDestroyed()) return;
    if (open === this.barOpen) return;
    this.barOpen = open;
    const d = this.display();
    this.bar.setBounds({
      x: d.bounds.x,
      y: d.bounds.y,
      width: d.bounds.width,
      height: open ? Math.min(BAR_OPEN_H, d.bounds.height) : BAR_H,
    });
  }

  reposition() {
    if (!this.notch || this.notch.isDestroyed()) return;
    const d = this.display();
    const work = d.workArea;
    if (this.bar && !this.bar.isDestroyed()) {
      this.bar.setBounds({
        x: d.bounds.x,
        y: d.bounds.y,
        width: d.bounds.width,
        height: this.barOpen ? Math.min(BAR_OPEN_H, d.bounds.height) : BAR_H,
      });
    }
    this.notch.setBounds({
      x: Math.round(d.bounds.x + (d.bounds.width - NOTCH_W) / 2),
      y: d.bounds.y,
      width: NOTCH_W,
      height: NOTCH_H,
    });
    this.dock.setBounds({
      x: work.x,
      y: work.y + work.height - DOCK_H,
      width: work.width,
      height: DOCK_H,
    });
  }

  /**
   * The renderer reporting whether the cursor is over something it drew.
   *
   * It owns its own layout, so it is the only thing that can answer that question
   * cheaply and correctly; this just turns the answer into a window property.
   */
  setSolid(which, solid) {
    if (!CAN_FORWARD) return;
    const win = which === 'dock' ? this.dock : which === 'bar' ? this.bar : this.notch;
    if (!win || win.isDestroyed()) return;
    const wanted = solid || (which === 'notch' && this.textFocus);
    if (wanted === this.solid[which]) return;
    this.solid[which] = wanted;
    win.setIgnoreMouseEvents(!wanted, { forward: true });
  }

  /**
   * Held solid while a text field is open, so the panel cannot go click-through
   * under the cursor mid-keystroke and drop the rest of what is being typed.
   */
  setTextFocus(on) {
    this.textFocus = !!on;
    if (!this.notch || this.notch.isDestroyed()) return;
    if (this.textFocus && CAN_FORWARD) {
      this.notch.setIgnoreMouseEvents(false);
      this.solid.notch = true;
    }
  }

  send(channel, payload) {
    for (const w of [this.bar, this.notch, this.dock]) {
      if (w && !w.isDestroyed()) w.webContents.send(channel, payload);
    }
  }

  destroy() {
    for (const w of [this.bar, this.notch, this.dock]) {
      if (w && !w.isDestroyed()) w.destroy();
    }
  }
}

module.exports = { Overlays, NOTCH_W, NOTCH_H, DOCK_H, BAR_H, CAN_FORWARD };
