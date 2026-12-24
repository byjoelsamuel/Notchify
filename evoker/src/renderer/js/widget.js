import {
  el, html, fill, clockText, dayText, partOfDay, moonPhase, isDarkHour, todayKey,
} from './util.js';

/**
 * The desktop widgets.
 *
 * One file for all five, because they share the clock tick, the settings feed and the
 * glass frame, and differ only in what they put inside it. Which one this window is
 * comes from the query string the main process loaded it with.
 */

const api = window.evoker;
const kind = new URLSearchParams(location.search).get('kind') || 'clock';
const host = el('widget');

let settings = {};
let state = { battery: null, network: null, media: null };
let weather = null;

/* ----------------------------------------------------------------- Clock */

const SVGNS = 'http://www.w3.org/2000/svg';

function node(name, attrs) {
  const element = document.createElementNS(SVGNS, name);
  for (const [k, v] of Object.entries(attrs)) element.setAttribute(k, v);
  return element;
}

/**
 * An analogue face, drawn fresh each tick.
 *
 * The hands are positioned rather than rotated by CSS so the hour hand can take the
 * minutes into account: an hour hand that jumps between the numerals is the detail
 * that makes a drawn clock look wrong.
 */
function analogue(size) {
  const r = size / 2;
  const svg = node('svg', { viewBox: `0 0 ${size} ${size}`, width: size, height: size });
  const now = new Date();

  svg.append(node('circle', {
    cx: r, cy: r, r: r - 1, fill: 'rgba(255,255,255,.03)',
    stroke: 'rgba(255,255,255,.1)', 'stroke-width': 1,
  }));

  for (let i = 0; i < 12; i++) {
    const angle = (i / 12) * Math.PI * 2 - Math.PI / 2;
    const major = i % 3 === 0;
    const outer = r - 6;
    const inner = outer - (major ? 6 : 3);
    svg.append(node('line', {
      x1: r + Math.cos(angle) * inner, y1: r + Math.sin(angle) * inner,
      x2: r + Math.cos(angle) * outer, y2: r + Math.sin(angle) * outer,
      stroke: major ? 'var(--ice-dim)' : 'var(--ice-faint)',
      'stroke-width': major ? 2 : 1, 'stroke-linecap': 'round',
    }));
  }

  const seconds = now.getSeconds() + now.getMilliseconds() / 1000;
  const minutes = now.getMinutes() + seconds / 60;
  const hours = (now.getHours() % 12) + minutes / 60;

  const hand = (fraction, length, width, colour) => {
    const angle = fraction * Math.PI * 2 - Math.PI / 2;
    return node('line', {
      x1: r - Math.cos(angle) * 6, y1: r - Math.sin(angle) * 6,
      x2: r + Math.cos(angle) * length, y2: r + Math.sin(angle) * length,
      stroke: colour, 'stroke-width': width, 'stroke-linecap': 'round',
    });
  };

  svg.append(hand(hours / 12, r * 0.5, 3.4, 'var(--ice)'));
  svg.append(hand(minutes / 60, r * 0.72, 2.4, 'var(--ice)'));
  svg.append(hand(seconds / 60, r * 0.76, 1.2, 'var(--accent)'));
  svg.append(node('circle', { cx: r, cy: r, r: 2.6, fill: 'var(--accent)' }));
  return svg;
}

function drawClock() {
  const now = new Date();
  const face = html('div');
  face.style.cssText = 'flex:none';
  fill(face, [analogue(126)]);

  const right = html('div');
  right.style.cssText = 'flex:1;display:flex;flex-direction:column;justify-content:center;min-width:0';

  const date = html('div', 'title', dayText(now));
  const time = html('div', 'display');
  time.style.cssText = 'font-size:42px;line-height:1.05;margin-top:2px';
  time.textContent = clockText(now, settings.clock24h !== false, false);

  const battery = state.battery;
  const barWrap = html('div', 'row');
  barWrap.style.cssText = 'gap:8px;margin-top:9px';
  const track = html('div');
  track.style.cssText =
    'width:52px;height:9px;border-radius:5px;background:rgba(255,255,255,.1);overflow:hidden;' +
    'border:1px solid rgba(255,255,255,.1)';
  const level = html('div');
  const percent = battery ? battery.percent : 100;
  level.style.cssText = `height:100%;width:${percent}%;border-radius:4px;background:${
    battery && !battery.charging && percent <= 20 ? 'var(--warn)' : 'var(--good)'
  }`;
  track.append(level);
  const text = html('div', 'muted', battery ? `${percent}%${battery.charging ? ' \u26A1' : ''}` : 'AC');
  text.style.cssText = 'font-size:12px;font-weight:600';
  fill(barWrap, [track, text]);

  fill(right, [date, time, barWrap]);

  host.style.flexDirection = 'row';
  host.style.alignItems = 'center';
  host.style.gap = '16px';
  fill(host, [face, right]);
}

/* --------------------------------------------------------------- Weather */

/** Each condition drawn from circles and paths rather than an icon font. */
function weatherGlyph(condition, size = 46) {
  const svg = node('svg', { viewBox: '0 0 48 48', width: size, height: size });
  const sun = (cx, cy, r) => {
    const g = node('g', {});
    g.append(node('circle', { cx, cy, r, fill: 'var(--amber)' }));
    for (let i = 0; i < 8; i++) {
      const a = (i / 8) * Math.PI * 2;
      g.append(node('line', {
        x1: cx + Math.cos(a) * (r + 3), y1: cy + Math.sin(a) * (r + 3),
        x2: cx + Math.cos(a) * (r + 6.5), y2: cy + Math.sin(a) * (r + 6.5),
        stroke: 'var(--amber)', 'stroke-width': 2, 'stroke-linecap': 'round',
      }));
    }
    return g;
  };
  const cloud = (dx, dy, fillColour) => {
    const g = node('g', {});
    for (const [cx, cy, r] of [[16, 30, 7], [24, 27, 9.5], [32, 30, 7]]) {
      g.append(node('circle', { cx: cx + dx, cy: cy + dy, r, fill: fillColour }));
    }
    g.append(node('rect', { x: 9 + dx, y: 30 + dy, width: 30, height: 8, rx: 4, fill: fillColour }));
    return g;
  };

  if (condition === 'clear') svg.append(sun(24, 24, 9));
  else if (condition === 'cloudy') { svg.append(sun(31, 17, 6)); svg.append(cloud(0, 0, 'var(--ice-dim)')); }
  else if (condition === 'overcast' || condition === 'fog') svg.append(cloud(0, -2, 'var(--ice-faint)'));
  else {
    svg.append(cloud(0, -5, 'var(--ice-faint)'));
    const drops = condition === 'snow' ? 'var(--ice)' : condition === 'storm' ? 'var(--amber)' : 'var(--blue-hot)';
    for (const x of [16, 24, 32]) {
      svg.append(node('line', {
        x1: x, y1: 35, x2: x - 2, y2: 42, stroke: drops, 'stroke-width': 2.4, 'stroke-linecap': 'round',
      }));
    }
  }
  return svg;
}

function drawWeather() {
  host.style.flexDirection = 'column';
  host.style.justifyContent = 'center';
  host.style.alignItems = 'center';
  host.style.gap = '4px';

  if (!weather || weather.error) {
    const glyph = weatherGlyph('cloudy', 44);
    const message = html('div', 'muted', weather ? weather.error : 'Set a location');
    message.style.cssText = 'font-size:11.5px;text-align:center;line-height:1.5;margin-top:8px';
    const hint = html('div', 'faint', 'Notch, then Settings');
    hint.style.cssText = 'font-size:9.5px;margin-top:3px';
    fill(host, [glyph, message, hint]);
    return;
  }

  const glyph = weatherGlyph(weather.condition, 48);
  const temperature = html('div', 'display', `${weather.temperature}\u00B0`);
  temperature.style.cssText = 'font-size:34px;margin-top:4px';
  const condition = html('div', 'muted', weather.condition);
  condition.style.cssText = 'font-size:12px;text-transform:capitalize';
  const place = html('div', 'faint', settings.weatherPlace || '');
  place.style.cssText =
    'font-size:9.5px;margin-top:3px;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
  fill(host, [glyph, temperature, condition, place]);
}

/* -------------------------------------------------------------- Greeting */

function drawGreeting() {
  const now = new Date();
  host.style.flexDirection = 'column';
  host.style.justifyContent = 'space-between';

  const top = html('div', 'row');
  top.style.cssText = 'justify-content:space-between;align-items:flex-start;gap:8px';
  const part = html('div', 'display', partOfDay(now));
  part.style.cssText = 'font-size:19px;letter-spacing:-.02em;line-height:1.15';

  // A disc that tracks the day: high and amber at noon, low and dim at night.
  const hours = now.getHours() + now.getMinutes() / 60;
  const daylight = hours >= 6 && hours <= 18;
  const disc = html('div');
  disc.style.cssText = `width:40px;height:40px;flex:none;border-radius:50%;
    background:radial-gradient(circle at 34% 30%, ${
      daylight ? '#ffd27a, var(--amber)' : '#9fb0d4, #4a5880'
    });
    box-shadow:0 0 22px -3px ${daylight ? 'var(--amber)' : 'rgba(159,176,212,.5)'}`;
  fill(top, [part, disc]);

  const moon = moonPhase(now);
  const lines = [
    `${moon.glyph}  ${moon.name}`,
    isDarkHour(now) ? 'The Dark Hour' : dayText(now),
  ];
  const bottom = html('div');
  bottom.style.cssText = 'display:flex;flex-direction:column;gap:3px';
  fill(bottom, lines.map((line, i) => {
    const row = html('div', i === 0 ? 'muted' : 'faint', line);
    row.style.fontSize = i === 0 ? '12px' : '10.5px';
    return row;
  }));

  fill(host, [top, bottom]);
}

/* -------------------------------------------------------------- Calendar */

function drawCalendar() {
  const now = new Date();
  const year = now.getFullYear();
  const month = now.getMonth();
  const first = new Date(year, month, 1).getDay();
  const length = new Date(year, month + 1, 0).getDate();

  host.style.flexDirection = 'column';
  host.style.gap = '9px';

  const caption = html('div', 'display',
    now.toLocaleDateString('en-GB', { month: 'long', year: 'numeric' }));
  caption.style.fontSize = '14px';

  const grid = html('div');
  grid.style.cssText = 'display:grid;grid-template-columns:repeat(7,1fr);gap:2px;flex:1';

  for (const day of ['S', 'M', 'T', 'W', 'T', 'F', 'S']) {
    const cell = html('div', 'w-label', day);
    cell.style.textAlign = 'center';
    grid.append(cell);
  }
  for (let i = 0; i < first; i++) grid.append(html('div'));
  for (let day = 1; day <= length; day++) {
    const today = day === now.getDate();
    const cell = html('div', null, String(day));
    cell.style.cssText = `text-align:center;font-size:11px;padding:3px 0;border-radius:6px;
      font-variant-numeric:tabular-nums;${
        today ? 'background:var(--accent);color:#fff;font-weight:700' : 'color:var(--ice-dim)'
      }`;
    grid.append(cell);
  }

  fill(host, [caption, grid]);
}

/* ----------------------------------------------------------------- Tasks */

function drawTasks() {
  const tasks = (settings.tasks || []).filter((t) => !t.done).slice(0, 6);
  host.style.flexDirection = 'column';
  host.style.gap = '8px';

  const caption = html('div', 'display', 'Tasks');
  caption.style.fontSize = '14px';
  const count = html('div', 'w-label', `${(settings.tasks || []).filter((t) => !t.done).length} open`);

  const head = html('div', 'row');
  head.style.justifyContent = 'space-between';
  fill(head, [caption, count]);

  const list = html('div');
  list.style.cssText = 'display:flex;flex-direction:column;gap:5px;flex:1;overflow:hidden';
  if (!tasks.length) {
    const empty = html('div', 'faint', 'Nothing to do');
    empty.style.cssText = 'font-size:11.5px;margin-top:6px';
    list.append(empty);
  }
  for (const task of tasks) {
    const row = html('div', 'row');
    row.style.gap = '7px';
    const dot = html('div');
    dot.style.cssText =
      'width:5px;height:5px;border-radius:50%;background:var(--accent);flex:none';
    const text = html('div', null, task.text);
    text.style.cssText =
      'font-size:11.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
    fill(row, [dot, text]);
    list.append(row);
  }

  fill(host, [head, list]);
}

/* ------------------------------------------------------------------ Boot */

const DRAW = {
  clock: drawClock,
  weather: drawWeather,
  greeting: drawGreeting,
  calendar: drawCalendar,
  tasks: drawTasks,
};

function draw() {
  document.documentElement.dataset.hour = isDarkHour() ? 'dark' : 'day';
  (DRAW[kind] || drawClock)();
}

api.onSettings((next) => {
  settings = next || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
  draw();
});

api.onState((next) => {
  state = next || state;
  // Only the clock shows anything from the system feed; the rest would be redrawing
  // for nothing once a second.
  if (kind === 'clock') draw();
});

api.settings.get().then((loaded) => {
  settings = loaded || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
  draw();
  if (kind === 'weather') refreshWeather();
});

async function refreshWeather() {
  weather = await api.weather.refresh();
  draw();
}

// The clock's second hand needs a frame rate; everything else changes by the minute.
setInterval(draw, kind === 'clock' ? 1000 : 30000);
if (kind === 'weather') setInterval(refreshWeather, 15 * 60 * 1000);

void todayKey;
