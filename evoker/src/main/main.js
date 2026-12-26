'use strict';

const { app, ipcMain, clipboard, shell, dialog, Tray, Menu, nativeImage } = require('electron');
const path = require('path');
const fs = require('fs');

const { Overlays } = require('./windows');
const { Widgets } = require('./widgets');
const { Store } = require('./store');
const { SystemBridge } = require('./services/bridge');
const net = require('./services/net');
const { ask } = require('./services/ask');
const windowList = require('./services/windows-list');
const arrange = require('./services/arrange');

// A single instance: two overlays stacked on the same notch would fight over the
// cursor and both would flicker.
if (!app.requestSingleInstanceLock()) app.quit();

// Transparent, always-on-top windows need the compositor left alone. Without this the
// overlay can come up opaque black on machines with certain drivers, which is a
// well-worn Electron trap on both Windows and Linux.
app.commandLine.appendSwitch('enable-transparent-visuals');
app.disableHardwareAcceleration();

const store = new Store();
const bridge = new SystemBridge();
const overlays = new Overlays();
const widgets = new Widgets(store);
let tray = null;

/** Clipboard history, newest first, in memory only. */
const clips = [];
let lastClip = '';

function pollClipboard() {
  let text = '';
  try {
    text = clipboard.readText();
  } catch {
    return;
  }
  if (!text || text === lastClip) return;
  lastClip = text;

  const limit = Math.max(1, Math.min(100, store.get('clipboardLimit')));
  // Re-copying something already held moves it to the front rather than duplicating it.
  const existing = clips.findIndex((c) => c.text === text);
  if (existing !== -1) clips.splice(existing, 1);
  clips.unshift({ id: Date.now() + Math.random(), text, at: Date.now() });
  clips.length = Math.min(clips.length, limit);
  overlays.send('clipboard', clips);
}

function trayIcon() {
  // Drawn rather than shipped as a file: a 16x16 blue square with a transparent notch
  // bitten out of the top, which is the app's whole idea in one glyph.
  const size = 16;
  const buffer = Buffer.alloc(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const i = (y * size + x) * 4;
      const inNotch = y < 5 && x > 4 && x < 11;
      const inBody = y > 1 && y < 15 && x > 1 && x < 14;
      const on = inBody && !inNotch;
      buffer[i] = on ? 0xff : 0; // B
      buffer[i + 1] = on ? 0x6b : 0; // G
      buffer[i + 2] = on ? 0x2f : 0; // R
      buffer[i + 3] = on ? 0xff : 0; // A
    }
  }
  return nativeImage.createFromBuffer(buffer, { width: size, height: size });
}

function buildTray() {
  tray = new Tray(trayIcon());
  tray.setToolTip('Evoker');
  tray.setContextMenu(
    Menu.buildFromTemplate([
      { label: 'Open panel', click: () => overlays.send('command', 'open') },
      { label: 'Settings', click: () => overlays.send('command', 'settings') },
      { type: 'separator' },
      {
        label: 'Show dock',
        type: 'checkbox',
        checked: store.get('showDock'),
        click: (item) => {
          store.set({ showDock: item.checked });
          overlays.send('settings', store.get());
        },
      },
      { type: 'separator' },
      { label: 'Quit Evoker', click: () => app.quit() },
    ])
  );
  tray.on('click', () => overlays.send('command', 'open'));
}

function wireIpc() {
  ipcMain.on('solid', (_e, { which, solid }) => overlays.setSolid(which, solid));
  ipcMain.on('bar:open', (_e, on) => overlays.setBarOpen(Boolean(on)));

  ipcMain.on('text-focus', (_e, on) => overlays.setTextFocus(on));
  ipcMain.on('media', (_e, command) => bridge.media(command));
  ipcMain.on('volume', (_e, delta) => bridge.setVolume(delta));
  ipcMain.on('brightness', (_e, value) => bridge.setBrightness(value));
  ipcMain.on('power', (_e, action) => bridge.power(action));
  ipcMain.on('quit', () => app.quit());

  ipcMain.handle('settings:get', () => store.get());
  ipcMain.handle('settings:set', (_e, patch) => {
    const next = store.set(patch || {});
    overlays.send('settings', next);
    widgets.send('settings', next);
    // A change to which widgets are on has to create or close windows, not just
    // repaint the ones already open.
    if (patch && patch.widgetsOn) widgets.sync();
    if (patch && 'showMenubar' in patch) overlays.setBarVisible(next.showMenubar !== false);
    return next;
  });

  ipcMain.handle('clipboard:write', (_e, text) => {
    if (typeof text !== 'string') return false;
    clipboard.writeText(text);
    lastClip = text;
    return true;
  });
  ipcMain.handle('clipboard:clear', () => {
    clips.length = 0;
    overlays.send('clipboard', clips);
    return true;
  });

  ipcMain.handle('shelf:add', (_e, paths) => addToShelf(paths));
  ipcMain.handle('shelf:remove', (_e, id) => {
    const shelf = store.get('shelf').filter((f) => f.id !== id);
    store.set({ shelf });
    return shelf;
  });
  ipcMain.handle('shelf:open', (_e, id) => {
    const item = store.get('shelf').find((f) => f.id === id);
    if (item) shell.openPath(item.path);
    return !!item;
  });
  ipcMain.handle('shelf:reveal', (_e, id) => {
    const item = store.get('shelf').find((f) => f.id === id);
    if (item) shell.showItemInFolder(item.path);
    return !!item;
  });
  ipcMain.handle('shelf:pick', async () => {
    const result = await dialog.showOpenDialog({
      properties: ['openFile', 'multiSelections'],
      title: 'Add to shelf',
    });
    if (result.canceled) return store.get('shelf');
    return addToShelf(result.filePaths);
  });

  ipcMain.handle('weather:refresh', async () => {
    const lat = store.get('weatherLat');
    const lon = store.get('weatherLon');
    if (lat == null || lon == null) return { error: 'no location set' };
    try {
      return await net.weather(lat, lon);
    } catch (error) {
      return { error: error.message };
    }
  });
  ipcMain.handle('weather:search', async (_e, place) => {
    try {
      const hit = await net.geocode(place);
      store.set({
        weatherLat: hit.lat,
        weatherLon: hit.lon,
        weatherPlace: `${hit.name}, ${hit.country}`,
      });
      return { ok: true, place: `${hit.name}, ${hit.country}` };
    } catch (error) {
      return { error: error.message };
    }
  });
  ipcMain.handle('prayer:refresh', async () => {
    const city = store.get('prayerCity');
    const country = store.get('prayerCountry');
    if (!city || !country) return { error: 'no city set' };
    try {
      return await net.prayer(city, country, store.get('prayerMethod'));
    } catch (error) {
      return { error: error.message };
    }
  });

  ipcMain.handle('ask', async (_e, prompt) => {
    try {
      const text = await ask({
        provider: store.get('askProvider'),
        model: store.get('askModel'),
        key: store.get('askKey'),
        prompt: String(prompt || '').slice(0, 4000),
      });
      return { text };
    } catch (error) {
      return { error: error.message };
    }
  });

  ipcMain.handle('windows:list', () => windowList.list());
  ipcMain.handle('windows:focus', (_e, id) => windowList.focus(id));
  // Arranging happens on whichever display the panel is on, so a window snapped from
  // a second monitor lands on that monitor rather than jumping to the primary.
  ipcMain.handle('windows:arrange', (_e, { hwnd, zone }) =>
    arrange.arrange(hwnd, zone, overlays.centre())
  );
  ipcMain.handle('windows:tile', (_e, hwnds) => arrange.tile(hwnds, overlays.centre()));
}

function addToShelf(paths) {
  const shelf = store.get('shelf').slice();
  for (const filePath of paths || []) {
    if (typeof filePath !== 'string') continue;
    if (shelf.some((f) => f.path === filePath)) continue;
    let size = 0;
    try {
      size = fs.statSync(filePath).size;
    } catch {
      continue; // Gone between the drop and the stat.
    }
    shelf.unshift({
      id: `${Date.now()}-${shelf.length}`,
      path: filePath,
      name: path.basename(filePath),
      ext: path.extname(filePath).replace('.', '').toLowerCase(),
      size,
    });
  }
  shelf.length = Math.min(shelf.length, 40);
  store.set({ shelf });
  return shelf;
}

app.whenReady().then(() => {
  overlays.create();
  overlays.setBarVisible(store.get('showMenubar') !== false);
  widgets.sync();
  wireIpc();
  buildTray();

  bridge.on('state', (state) => {
    overlays.send('state', state);
    widgets.send('state', state);
  });
  bridge.start();

  setInterval(pollClipboard, 600);

  // The renderers ask for settings themselves, but pushing once on start saves every
  // widget having to wait a round trip before it can draw anything.
  setTimeout(() => {
    overlays.send('settings', store.get());
    widgets.send('settings', store.get());
    overlays.send('clipboard', clips);
  }, 400);
});

app.on('window-all-closed', (event) => event.preventDefault());
app.on('before-quit', () => {
  bridge.stop();
  widgets.destroy();
  overlays.destroy();
});
