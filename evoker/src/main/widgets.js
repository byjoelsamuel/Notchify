'use strict';

const { BrowserWindow, screen } = require('electron');
const path = require('path');

/**
 * Desktop widgets: small windows that live on the wallpaper.
 *
 * Unlike the notch and the dock these are deliberately NOT always on top. A widget
 * is something to glance at when the desktop is showing, not something to float over
 * the work; anything else and they would sit on top of a full-screen editor forever.
 * That is why a maximised window hides them, which is the behaviour people expect
 * from desktop widgets and not from an overlay.
 *
 * Each is its own window sized to its content, so dragging is the window moving and
 * the saved position is simply its bounds.
 */

const SPECS = {
  clock: { width: 392, height: 186, x: 42, y: 62 },
  weather: { width: 192, height: 192, x: 42, y: 268 },
  greeting: { width: 192, height: 192, x: 252, y: 268 },
  calendar: { width: 216, height: 236, x: 42, y: 478 },
  tasks: { width: 216, height: 236, x: 278, y: 478 },
};

class Widgets {
  constructor(store) {
    this.store = store;
    this.windows = new Map();
  }

  /** Where a widget should sit: its saved spot, or the default, clamped on screen. */
  placement(kind) {
    const spec = SPECS[kind];
    const saved = (this.store.get('widgets') || {})[kind] || {};
    const work = screen.getPrimaryDisplay().workArea;

    let x = Number.isFinite(saved.x) ? saved.x : work.x + spec.x;
    let y = Number.isFinite(saved.y) ? saved.y : work.y + spec.y;

    // A widget saved on a monitor that has since been unplugged would otherwise be
    // created off screen, where it cannot be dragged back.
    const onAnyDisplay = screen.getAllDisplays().some((d) => {
      const b = d.workArea;
      return x >= b.x - spec.width + 60 && x <= b.x + b.width - 60 && y >= b.y && y <= b.y + b.height - 40;
    });
    if (!onAnyDisplay) {
      x = work.x + spec.x;
      y = work.y + spec.y;
    }
    return { ...spec, x: Math.round(x), y: Math.round(y) };
  }

  enabled() {
    const chosen = this.store.get('widgetsOn') || [];
    return Object.keys(SPECS).filter((kind) => chosen.includes(kind));
  }

  sync() {
    const wanted = new Set(this.enabled());

    for (const [kind, win] of this.windows) {
      if (!wanted.has(kind)) {
        if (!win.isDestroyed()) win.destroy();
        this.windows.delete(kind);
      }
    }

    for (const kind of wanted) {
      if (this.windows.has(kind)) continue;
      this.windows.set(kind, this.create(kind));
    }
  }

  create(kind) {
    const place = this.placement(kind);
    const win = new BrowserWindow({
      ...place,
      frame: false,
      transparent: true,
      resizable: false,
      skipTaskbar: true,
      hasShadow: false,
      // Not always on top: see the note at the head of this file.
      alwaysOnTop: false,
      maximizable: false,
      minimizable: false,
      fullscreenable: false,
      show: false,
      webPreferences: {
        preload: path.join(__dirname, 'preload.js'),
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: false,
        backgroundThrottling: false,
      },
    });

    win.loadFile(path.join(__dirname, '..', 'renderer', 'widget.html'), {
      query: { kind },
    });
    win.once('ready-to-show', () => win.showInactive());

    // The drag is a CSS app-region, which gives no end event in the renderer, so the
    // window's own move is what gets persisted.
    let saveTimer = null;
    win.on('move', () => {
      clearTimeout(saveTimer);
      saveTimer = setTimeout(() => {
        if (win.isDestroyed()) return;
        const [x, y] = win.getPosition();
        const widgets = { ...(this.store.get('widgets') || {}) };
        widgets[kind] = { x, y };
        this.store.set({ widgets });
      }, 400);
    });

    return win;
  }

  send(channel, payload) {
    for (const win of this.windows.values()) {
      if (!win.isDestroyed()) win.webContents.send(channel, payload);
    }
  }

  destroy() {
    for (const win of this.windows.values()) {
      if (!win.isDestroyed()) win.destroy();
    }
    this.windows.clear();
  }
}

module.exports = { Widgets, WIDGET_KINDS: Object.keys(SPECS) };
