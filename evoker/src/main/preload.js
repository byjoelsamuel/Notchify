'use strict';

const { contextBridge, ipcRenderer } = require('electron');

/**
 * The only path between the interface and the machine.
 *
 * Node stays out of the renderer entirely: the UI gets this list of verbs and nothing
 * else, so a bug in a widget cannot reach the filesystem and a pasted clipboard entry
 * is never anything but a string.
 */

const on = (channel) => (handler) => {
  const wrapped = (_event, payload) => handler(payload);
  ipcRenderer.on(channel, wrapped);
  return () => ipcRenderer.removeListener(channel, wrapped);
};

contextBridge.exposeInMainWorld('evoker', {
  onState: on('state'),
  onClipboard: on('clipboard'),
  onSettings: on('settings'),
  onNotify: on('notify'),
  onCommand: on('command'),

  setSolid: (which, solid) => ipcRenderer.send('solid', { which, solid }),
  bar: { open: (on) => ipcRenderer.send('bar:open', Boolean(on)) },
  setTextFocus: (on) => ipcRenderer.send('text-focus', on),

  media: (command) => ipcRenderer.send('media', command),
  volume: (delta) => ipcRenderer.send('volume', delta),
  brightness: (value) => ipcRenderer.send('brightness', value),
  power: (action) => ipcRenderer.send('power', action),

  settings: {
    get: () => ipcRenderer.invoke('settings:get'),
    set: (patch) => ipcRenderer.invoke('settings:set', patch),
  },
  clipboard: {
    write: (text) => ipcRenderer.invoke('clipboard:write', text),
    clear: () => ipcRenderer.invoke('clipboard:clear'),
  },
  shelf: {
    add: (paths) => ipcRenderer.invoke('shelf:add', paths),
    remove: (id) => ipcRenderer.invoke('shelf:remove', id),
    open: (id) => ipcRenderer.invoke('shelf:open', id),
    reveal: (id) => ipcRenderer.invoke('shelf:reveal', id),
    pick: () => ipcRenderer.invoke('shelf:pick'),
  },
  weather: {
    refresh: () => ipcRenderer.invoke('weather:refresh'),
    search: (place) => ipcRenderer.invoke('weather:search', place),
  },
  prayer: { refresh: () => ipcRenderer.invoke('prayer:refresh') },
  ask: (prompt) => ipcRenderer.invoke('ask', prompt),
  windows: {
    list: () => ipcRenderer.invoke('windows:list'),
    focus: (id) => ipcRenderer.invoke('windows:focus', id),
    arrange: (hwnd, zone) => ipcRenderer.invoke('windows:arrange', { hwnd, zone }),
    tile: (hwnds) => ipcRenderer.invoke('windows:tile', hwnds),
  },
  quit: () => ipcRenderer.send('quit'),
  platform: process.platform,
});
