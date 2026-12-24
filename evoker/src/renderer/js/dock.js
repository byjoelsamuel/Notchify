import { html, fill, icon, PATHS, clockText, partOfDay, mmss } from './util.js';
import { createDotClock } from './dotclock.js';

/**
 * The dock: readouts and running applications along the bottom edge.
 *
 * It sits mostly off screen and rises when the cursor reaches the last few pixels, so
 * it costs no space until it is wanted. Application marks come from the process name
 * rather than the executable's icon: extracting a real icon needs a native call, and
 * a monogram reads well enough at this size.
 */

const api = window.evoker;
const dock = document.getElementById('dock');
const tip = document.getElementById('tip');
const appsHost = document.getElementById('apps');

let apps = [];
let up = false;
let solid = false;
let settings = {};
let media = null;
let battery = null;
let measuredAt = 0;

/* ----------------------------------------------------------------- Clock */

const dotClock = createDotClock('00:00');
document.getElementById('tile-clock').append(dotClock.svg);

/* ----------------------------------------------------------------- Media */

const mediaArt = document.getElementById('media-art');
const mediaTitle = document.getElementById('media-title');
const mediaFill = document.getElementById('media-fill');
mediaArt.append(icon('M12 3v10.6A4 4 0 1014 17V7h4V3h-6z', 19));

for (const [id, path, command] of [
  ['media-prev', PATHS.prev, 'previous'],
  ['media-play', PATHS.play, 'playpause'],
  ['media-next', PATHS.next, 'next'],
]) {
  const button = document.getElementById(id);
  button.append(icon(path, 13));
  button.addEventListener('click', () => api.media(command));
}

function mediaPosition() {
  if (!media) return 0;
  const base = media.position || 0;
  if (!media.playing) return base;
  // Windows reports the position and when it was sampled, not a live counter.
  return Math.min(media.duration || 0, base + (Date.now() - measuredAt));
}

function drawMedia() {
  if (!media || !media.title) {
    mediaTitle.textContent = 'No music playing';
    mediaFill.style.width = '0%';
    mediaArt.style.opacity = '0.45';
    document.getElementById('media-play').replaceChildren(icon(PATHS.play, 13));
    return;
  }
  mediaArt.style.opacity = '1';
  mediaTitle.textContent = media.artist ? `${media.title} \u00B7 ${media.artist}` : media.title;
  document.getElementById('media-play').replaceChildren(
    icon(media.playing ? PATHS.pause : PATHS.play, 13)
  );
  const total = media.duration || 0;
  mediaFill.style.width = total ? `${Math.min(100, (mediaPosition() / total) * 100)}%` : '0%';
}

/* --------------------------------------------------------------- Weather */

const SVGNS = 'http://www.w3.org/2000/svg';
const arcHost = document.getElementById('weather-arc');

/**
 * The sun's path across the day, with a marker at the present hour.
 *
 * Sunrise and sunset are approximated at six and eighteen rather than computed: the
 * arc is a sense of where the day has got to, not an almanac, and a wrong-by-an-hour
 * marker on a 100-pixel curve is not a thing anyone can see.
 */
function drawArc() {
  const w = 100;
  const h = 17;
  const svg = document.createElementNS(SVGNS, 'svg');
  svg.setAttribute('viewBox', `0 0 ${w} ${h}`);
  svg.setAttribute('preserveAspectRatio', 'none');
  svg.style.cssText = 'width:100%;height:100%';

  const path = document.createElementNS(SVGNS, 'path');
  path.setAttribute('d', `M 2 ${h - 2} Q ${w / 2} -6 ${w - 2} ${h - 2}`);
  path.setAttribute('fill', 'none');
  path.setAttribute('stroke', 'rgba(255,255,255,.16)');
  path.setAttribute('stroke-width', '1.5');

  const now = new Date();
  const hours = now.getHours() + now.getMinutes() / 60;
  const t = Math.max(0, Math.min(1, (hours - 6) / 12));
  // Point on the quadratic at t, which is where the marker sits.
  const x = (1 - t) * (1 - t) * 2 + 2 * (1 - t) * t * (w / 2) + t * t * (w - 2);
  const y = (1 - t) * (1 - t) * (h - 2) + 2 * (1 - t) * t * -6 + t * t * (h - 2);

  const sun = document.createElementNS(SVGNS, 'circle');
  sun.setAttribute('cx', x);
  sun.setAttribute('cy', Math.max(2.5, y));
  sun.setAttribute('r', 3);
  sun.setAttribute('fill', hours >= 6 && hours <= 18 ? 'var(--amber)' : 'var(--ice-faint)');

  svg.append(path, sun);
  fill(arcHost, [svg]);
}

/* --------------------------------------------------------------- Battery */

const batteryHost = document.getElementById('battery-ring');

function drawBattery() {
  const size = 40;
  const width = 3.5;
  const radius = (size - width) / 2;
  const circumference = 2 * Math.PI * radius;
  const percent = battery ? battery.percent : 100;
  const fraction = percent / 100;

  const svg = document.createElementNS(SVGNS, 'svg');
  svg.setAttribute('viewBox', `0 0 ${size} ${size}`);
  svg.setAttribute('width', size);
  svg.setAttribute('height', size);

  const track = document.createElementNS(SVGNS, 'circle');
  for (const [k, v] of Object.entries({
    cx: size / 2, cy: size / 2, r: radius, fill: 'none',
    stroke: 'rgba(255,255,255,.1)', 'stroke-width': width,
  })) track.setAttribute(k, v);

  const arc = document.createElementNS(SVGNS, 'circle');
  const colour = !battery ? 'var(--ice-faint)'
    : battery.charging ? 'var(--good)'
    : percent <= 20 ? 'var(--warn)'
    : 'var(--good)';
  for (const [k, v] of Object.entries({
    cx: size / 2, cy: size / 2, r: radius, fill: 'none', stroke: colour,
    'stroke-width': width, 'stroke-linecap': 'round',
    'stroke-dasharray': circumference,
    'stroke-dashoffset': circumference * (1 - fraction),
    transform: `rotate(-90 ${size / 2} ${size / 2})`,
  })) arc.setAttribute(k, v);

  const text = document.createElementNS(SVGNS, 'text');
  for (const [k, v] of Object.entries({
    x: size / 2, y: size / 2 + 4, 'text-anchor': 'middle',
    fill: 'var(--ice)', 'font-size': 12, 'font-weight': 600,
  })) text.setAttribute(k, v);
  text.textContent = battery ? String(percent) : 'AC';

  svg.append(track, arc, text);
  fill(batteryHost, [svg]);
}

/* ------------------------------------------------------------------ Apps */

function monogram(name) {
  const cleaned = name.replace(/\.exe$/i, '').replace(/[^A-Za-z0-9 ]/g, ' ').trim();
  const words = cleaned.split(/\s+/).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return cleaned.slice(0, 2).toUpperCase() || '?';
}

function drawApps() {
  fill(
    appsHost,
    apps.map((app) => {
      const tile = html('div', 'app');
      tile.append(html('div', 'glyph', monogram(app.name)), html('div', 'dot-run'));
      tile.addEventListener('mouseenter', () => {
        tip.textContent = app.title || app.name;
        tip.classList.add('on');
        const box = tile.getBoundingClientRect();
        tip.style.left = `${box.left + box.width / 2 - tip.offsetWidth / 2}px`;
        tip.style.top = `${box.top - tip.offsetHeight - 10}px`;
      });
      tile.addEventListener('mouseleave', () => tip.classList.remove('on'));
      tile.addEventListener('click', () => api.windows.focus(app.id));
      return tile;
    })
  );
}

/* ----------------------------------------------------------------- Hover */

function onMove(x, y) {
  const height = window.innerHeight;
  if (!settings.showDock) {
    if (solid) { solid = false; api.setSolid('dock', false); }
    return;
  }

  const box = dock.getBoundingClientRect();
  const overDock = up && x >= box.left - 14 && x <= box.right + 14 && y >= box.top - 12;
  const atEdge = y >= height - 4;
  const want = overDock || atEdge;

  if (want !== solid) {
    solid = want;
    api.setSolid('dock', want);
  }
  if (want === up) return;
  up = want;
  dock.classList.toggle('up', up);
  if (up) refresh();
}

document.addEventListener('mousemove', (event) => onMove(event.clientX, event.clientY));
document.addEventListener('mouseleave', () => {
  solid = false;
  up = false;
  api.setSolid('dock', false);
  dock.classList.remove('up');
  tip.classList.remove('on');
});

/* ------------------------------------------------------------------ Data */

api.onSettings((next) => {
  settings = next || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
  dock.style.display = settings.showDock ? 'flex' : 'none';
  draw();
});

api.onState((state) => {
  const previous = media;
  media = state && state.media;
  battery = state && state.battery;
  if (!previous || !media || previous.title !== media.title || previous.position !== media.position) {
    measuredAt = Date.now();
  }
  drawMedia();
  drawBattery();
});

async function refresh() {
  const next = await api.windows.list();
  // Rebuilding on every rise would restart a hover scale mid-gesture, so only a real
  // change to the row is worth redrawing.
  const same = next.length === apps.length && next.every((app, i) => app.id === apps[i].id);
  apps = next;
  if (!same) drawApps();
}

function draw() {
  const now = new Date();
  dotClock.update(clockText(now, settings.clock24h !== false, false).replace(/\s?[AP]M/, ''));
  document.getElementById('weather-part').textContent = partOfDay(now);
  document.getElementById('weather-place').textContent = settings.weatherPlace || 'Set location';
  drawArc();
  drawMedia();
  drawBattery();
}

api.settings.get().then((loaded) => {
  settings = loaded || {};
  dock.style.display = settings.showDock ? 'flex' : 'none';
  draw();
  refresh();
});

setInterval(() => {
  draw();
  if (up) refresh();
}, 1000);
