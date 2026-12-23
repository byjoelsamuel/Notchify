import { html, fill } from './util.js';

/**
 * The dock: the running applications, along the bottom edge.
 *
 * It sits mostly off screen and rises when the cursor reaches the last few pixels, so
 * it costs no space until it is wanted. Icons come from the process name rather than
 * the executable, because extracting a real icon needs a native call and a monogram on
 * the house slant reads well enough at this size.
 */

const api = window.evoker;
const dock = document.getElementById('dock');
const tip = document.getElementById('tip');

let apps = [];
let up = false;
let solid = false;
let settings = {};

/* A short list of names worth a recognisable letter pair rather than one. */
function monogram(name) {
  const cleaned = name.replace(/\.exe$/i, '').replace(/[^A-Za-z0-9 ]/g, ' ').trim();
  const words = cleaned.split(/\s+/).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return cleaned.slice(0, 2).toUpperCase() || '?';
}

function draw() {
  const tiles = apps.map((app) => {
    const tile = html('div', 'app');

    const glyph = html('div', 'glyph', monogram(app.name));
    const dot = html('div', 'dot');

    tile.append(glyph, dot);
    tile.addEventListener('mouseenter', () => {
      tip.textContent = app.title || app.name;
      tip.classList.add('on');
      const box = tile.getBoundingClientRect();
      const host = dock.getBoundingClientRect();
      tip.style.left = `${box.left - host.left + box.width / 2 - tip.offsetWidth / 2}px`;
    });
    tile.addEventListener('mouseleave', () => tip.classList.remove('on'));
    tile.addEventListener('click', () => api.windows.focus(app.id));
    return tile;
  });

  fill(dock, [tip, ...tiles]);
}

/**
 * The dock rises when the cursor reaches the last few pixels of the screen, and
 * stays up while the pointer is anywhere over it. Any taller a trigger and it would
 * open while the cursor merely crossed the taskbar on its way somewhere else.
 */
function onMove(x, y) {
  const height = window.innerHeight;
  if (!settings.showDock) {
    if (solid) { solid = false; api.setSolid('dock', false); }
    return;
  }

  const box = dock.getBoundingClientRect();
  const overDock = up && x >= box.left - 14 && x <= box.right + 14 && y >= box.top - 12;
  const atEdge = y >= height - 4;
  const wantSolid = overDock || atEdge;

  if (wantSolid !== solid) {
    solid = wantSolid;
    api.setSolid('dock', wantSolid);
  }

  const wantUp = overDock || atEdge;
  if (wantUp === up) return;
  up = wantUp;
  dock.classList.toggle('up', up);
  if (up) refresh();
}

document.addEventListener('mousemove', (event) => onMove(event.clientX, event.clientY));
document.addEventListener('mouseleave', () => {
  solid = false;
  up = false;
  api.setSolid('dock', false);
  dock.classList.remove('up');
});

api.onSettings((next) => {
  settings = next || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
  dock.style.display = settings.showDock ? 'flex' : 'none';
});

async function refresh() {
  const next = await api.windows.list();
  // Redrawing on every rise would restart the hover scale mid-gesture, so only a real
  // change to the row is worth rebuilding.
  const same =
    next.length === apps.length && next.every((app, i) => app.id === apps[i].id);
  apps = next;
  if (!same) draw();
}

api.settings.get().then((loaded) => {
  settings = loaded || {};
  dock.style.display = settings.showDock ? 'flex' : 'none';
  refresh();
});

setInterval(() => {
  if (up) refresh();
}, 2500);
