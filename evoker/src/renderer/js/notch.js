import {
  el, html, fill, clockText, dayText, moonPhase, isDarkHour, partOfDay, ring,
} from './util.js';
import * as musicPage from './pages/music.js';
import * as focusPage from './pages/focus.js';
import * as dailyPage from './pages/daily.js';
import * as stagePage from './pages/stage.js';
import * as controlPage from './pages/control.js';
import * as askPage from './pages/ask.js';
import { mountSettings } from './settings.js';

const api = window.evoker;

/**
 * The notch's state machine and the glue between the panel and the main process.
 *
 * Three states: collapsed, peek and open. Hover opens, leaving closes after a grace
 * period, and a track change or a notification raises a peek that falls back by itself.
 * Opening is sticky once clicked, because a panel that collapses while you are reading
 * it is the single most irritating thing a hover interface can do.
 */

const PEEK_MS = 3600;
const CLOSE_GRACE_MS = 380;

let settings = {};
let systemState = { media: null, battery: null, network: null, brightness: null };
let pinned = false;
let solid = false;
let closeTimer = null;
let peekTimer = null;
let activePage = 'home';

const panel = el('panel');
const pages = {};

/* --------------------------------------------------------------- Context */

function notify(title, sub) {
  if (settings.quietMode) return;
  showPeek(title, sub || '');
}

const ctx = {
  api,
  settings: () => settings,
  moon: () => moonPhase(),
  notify,
  textFocus: (on) => api.setTextFocus(on),
  save: (patch) => api.settings.set(patch),
  refresh: () => api.settings.get().then(applySettings),
};

/* ----------------------------------------------------------------- Hover */

/**
 * Whether the cursor is over something the panel actually drew.
 *
 * The window is far larger than the panel so that expanding needs no resize, which
 * means most of it is empty and must not swallow clicks. While collapsed, the target
 * is a strip wider and taller than the pill: the cursor should not have to land on a
 * 34-pixel bar for the thing to open.
 */
function overPanel(x, y) {
  const box = panel.getBoundingClientRect();
  if (panel.classList.contains('open')) {
    return x >= box.left - 8 && x <= box.right + 8 && y >= box.top && y <= box.bottom + 8;
  }
  return x >= box.left - 24 && x <= box.right + 24 && y <= 48;
}

function onMove(x, y) {
  const over = overPanel(x, y);
  if (over !== solid) {
    solid = over;
    api.setSolid('notch', over);
  }
  if (over) {
    clearTimeout(closeTimer);
    if (!panel.classList.contains('open')) open();
  } else if (!pinned && panel.classList.contains('open')) {
    clearTimeout(closeTimer);
    closeTimer = setTimeout(collapse, CLOSE_GRACE_MS);
  }
}

document.addEventListener('mousemove', (event) => onMove(event.clientX, event.clientY));
document.addEventListener('mouseleave', () => {
  solid = false;
  api.setSolid('notch', false);
  if (!pinned) {
    clearTimeout(closeTimer);
    closeTimer = setTimeout(collapse, CLOSE_GRACE_MS);
  }
});

/* ---------------------------------------------------------------- States */

function open() {
  clearTimeout(closeTimer);
  clearTimeout(peekTimer);
  panel.classList.remove('peek');
  panel.classList.add('open');
  pages[activePage]?.draw?.();
}

function collapse() {
  if (pinned) return;
  panel.classList.remove('open', 'peek');
  api.setTextFocus(false);
}

function showPeek(title, sub, art) {
  if (panel.classList.contains('open')) return;
  el('peek-title').textContent = title;
  el('peek-sub').textContent = sub || '';
  el('peek-art').style.background = art || 'var(--ink)';
  panel.classList.add('peek');
  clearTimeout(peekTimer);
  peekTimer = setTimeout(() => panel.classList.remove('peek'), PEEK_MS);
}

/* -------------------------------------------------------------- Settings */

function applySettings(next) {
  settings = next || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
  // The wide layout changes the panel's width, so it has to be on the panel itself
  // and not only on the grid inside it.
  panel.classList.toggle('wide', !!settings.wideHome);
  el('home-grid').classList.toggle('wide', !!settings.wideHome);
  for (const page of Object.values(pages)) page.draw?.();
  drawChrome();
}

api.onSettings(applySettings);
api.onState((state) => {
  const previous = systemState.media;
  systemState = state || {};
  pages.music?.setMedia(systemState.media);
  pages.control?.setBrightness(systemState.brightness);

  const track = systemState.media;
  if (track && track.title && (!previous || previous.title !== track.title)) {
    if (!settings.quietMode) showPeek(track.title, track.artist || '');
  }
  drawChrome();
});
let latestClip = '';
api.onClipboard((clips) => {
  pages.daily?.setClips(clips);
  latestClip = clips && clips.length ? clips[0].text : '';
  drawChrome();
});
api.onCommand((command) => {
  if (command === 'open') {
    pinned = true;
    open();
  }
  if (command === 'settings') {
    pinned = true;
    open();
    selectPage('settings');
  }
});
api.onNotify(({ title, body }) => notify(title, body));

/* ----------------------------------------------------------------- Pages */

function selectPage(name) {
  activePage = name;
  for (const section of document.querySelectorAll('.page')) {
    section.classList.toggle('on', section.id === `page-${name}`);
  }
  for (const tab of document.querySelectorAll('.tab')) {
    tab.classList.toggle('on', tab.dataset.page === name);
  }
  const page = pages[name];
  page?.draw?.();
  // Re-run the entrance animation so switching tabs reads as a move, not a swap.
  const section = el(`page-${name}`);
  if (section) {
    section.classList.remove('wipe');
    void section.offsetWidth;
    section.classList.add('wipe');
  }
}

for (const tab of document.querySelectorAll('.tab')) {
  tab.addEventListener('click', () => selectPage(tab.dataset.page));
}

el('btn-close').addEventListener('click', () => {
  pinned = false;
  collapse();
});
el('btn-settings').addEventListener('click', () =>
  selectPage(activePage === 'settings' ? 'home' : 'settings')
);
el('pill').addEventListener('click', () => {
  pinned = true;
  open();
});
el('peek').addEventListener('click', () => {
  pinned = true;
  open();
  selectPage('music');
});

/* ---------------------------------------------------------------- Chrome */

function drawChrome() {
  const now = new Date();
  const moon = moonPhase(now);

  document.documentElement.dataset.hour = isDarkHour(now) ? 'dark' : 'day';

  el('pill-clock').textContent = clockText(now, settings.clock24h !== false, false);
  el('home-clock').textContent = clockText(now, settings.clock24h !== false, settings.showSeconds);
  el('home-day').textContent = dayText(now);
  // The topbar says what kind of time it is; Home already carries the date.
  el('top-date').textContent = partOfDay(now);
  el('top-moon').textContent = `${moon.glyph}  ${moon.name}`;
  el('pill-moon').textContent = moon.glyph;
  el('moon-glyph').textContent = moon.glyph;
  el('moon-name').textContent = moon.name;
  el('moon-sub').textContent =
    moon.fullIn === 0 ? 'Full tonight' : `Full in ${moon.fullIn} day${moon.fullIn === 1 ? '' : 's'}`;

  const media = systemState.media;
  const playing = !!(media && media.playing && media.title);
  el('pill-eq').hidden = !media || !media.title;
  el('pill-eq').classList.toggle('paused', !playing);
  el('pill-note').textContent = media && media.title ? media.title.slice(0, 18) : '';
  el('peek-eq').classList.toggle('paused', !playing);
  el('home-track').textContent = media && media.title ? media.title : 'Nothing playing';
  el('home-artist').textContent = (media && media.artist) || '—';

  const battery = systemState.battery;
  const batteryText = battery ? `${battery.percent}%${battery.charging ? ' \u26A1' : ''}` : 'AC';
  el('pill-batt').textContent = battery ? `${battery.percent}%` : '';
  el('chip-batt-text').textContent = batteryText;
  el('chip-batt').classList.toggle('alert', !!battery && !battery.charging && battery.percent <= 20);

  const network = systemState.network;
  el('chip-net-text').textContent = network && network.online ? network.name || network.kind : 'Offline';
  el('chip-net').classList.toggle('alert', !(network && network.online));

  const task = pages.daily?.nextTask?.();
  el('home-task').textContent = task || 'No tasks';

  drawWater();
  if (pages.focus?.isRunning?.() && !media?.title) {
    el('pill-note').textContent = pages.focus.label();
  }

  if (settings.wideHome) drawWideColumn(battery, network);
}

/** Only drawn when the third column is on screen; otherwise it is wasted work. */
function drawWideColumn(battery, network) {
  const running = pages.focus?.isRunning?.();
  el('home-focus').textContent = pages.focus?.label?.() || '--:--';
  el('home-focus-sub').textContent = running ? 'Running' : 'Not running';

  const parts = [];
  parts.push(battery ? `Battery ${battery.percent}%${battery.charging ? ', charging' : ''}` : 'On mains power');
  parts.push(network && network.online ? `Online via ${network.kind}` : 'Offline');
  if (typeof systemState.brightness === 'number') parts.push(`Brightness ${systemState.brightness}%`);
  fill(el('home-system'), parts.map((line) => html('div', null, line)));

  el('home-clip').textContent = latestClip
    ? latestClip.replace(/\s+/g, ' ').trim().slice(0, 60) || '(whitespace)'
    : 'Nothing yet';
}

function drawWater() {
  const goal = Math.max(1, settings.waterGoal || 8);
  const count = dailyPage.waterToday(settings);
  el('water-count').textContent = `${count} / ${goal}`;
  fill(el('water-ring'), [ring(count / goal, 46, 5)]);
}

el('water-add').addEventListener('click', () => {
  dailyPage.addWater(settings, (patch) => api.settings.set(patch).then(applySettings));
});

/* ------------------------------------------------------- Weather, prayer */

async function refreshWeather() {
  if (settings.weatherLat == null) return;
  const result = await api.weather.refresh();
  if (result.error) {
    el('home-weather-body').textContent = result.error;
    return;
  }
  const body = el('home-weather-body');
  fill(body, [
    (() => {
      const temperature = html('div', 'display', `${result.temperature}\u00B0`);
      temperature.style.fontSize = '28px';
      return temperature;
    })(),
    html('div', 'muted', `${result.condition}, feels like ${result.feelsLike}\u00B0`),
    html('div', 'faint', `${settings.weatherPlace || ''}`),
  ]);
  el('chip-weather').hidden = false;
  el('chip-weather-text').textContent = `${result.temperature}\u00B0 ${result.condition}`;
}

async function refreshPrayer() {
  el('home-prayer').hidden = !settings.showPrayer;
  if (!settings.showPrayer) return;
  const result = await api.prayer.refresh();
  if (result.error) {
    el('prayer-next').textContent = result.error;
    return;
  }
  const now = new Date();
  const minutes = now.getHours() * 60 + now.getMinutes();
  const upcoming = result.times.find((t) => {
    const [h, m] = t.time.split(':').map(Number);
    return h * 60 + m > minutes;
  });
  const next = upcoming || result.times[0];
  el('prayer-next').textContent = next ? `${next.name} at ${next.time}` : '—';
}

/* ------------------------------------------------------------------ Drop */

/* Dropping a file anywhere on the panel puts it on the shelf. */
document.addEventListener('dragover', (event) => {
  event.preventDefault();
  if (!panel.classList.contains('open')) open();
  panel.style.outline = '2px solid var(--accent)';
});
document.addEventListener('dragleave', () => (panel.style.outline = 'none'));
document.addEventListener('drop', (event) => {
  event.preventDefault();
  panel.style.outline = 'none';
  const paths = [...(event.dataTransfer?.files || [])].map((f) => f.path).filter(Boolean);
  if (!paths.length) return;
  api.shelf.add(paths).then(() => {
    ctx.refresh();
    selectPage('daily');
    notify('Added to shelf', `${paths.length} file${paths.length === 1 ? '' : 's'}`);
  });
});

/* ------------------------------------------------------------------ Boot */

pages.music = musicPage.mount(ctx);
pages.focus = focusPage.mount(ctx);
pages.daily = dailyPage.mount(ctx);
pages.stage = stagePage.mount(ctx);
pages.control = controlPage.mount(ctx);
pages.ask = askPage.mount(ctx);
pages.settings = mountSettings(ctx, { refreshWeather, refreshPrayer });

api.settings.get().then((loaded) => {
  applySettings(loaded);
  refreshWeather();
  refreshPrayer();
});

setInterval(() => {
  drawChrome();
  pages.focus.tick();
  if (panel.classList.contains('open') && activePage === 'music') pages.music.draw();
}, 250);

/* Weather and prayer times move slowly; once every fifteen minutes is plenty. */
setInterval(() => {
  refreshWeather();
  refreshPrayer();
}, 15 * 60 * 1000);


