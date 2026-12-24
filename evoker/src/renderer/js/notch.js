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
 * The notch's state machine, and the glue between the panel and the main process.
 *
 * Three states: collapsed, peek and open. Hover opens, leaving closes after a grace
 * period, and a track change or a notification raises a peek that falls back by
 * itself. Opening is sticky once clicked, because a panel that collapses while it is
 * being read is the most irritating thing a hover interface can do.
 */

const PEEK_MS = 3600;
const CLOSE_GRACE_MS = 380;

/** Page order, which is also the order the dots and the arrows walk. */
const PAGES = ['home', 'music', 'focus', 'daily', 'stage', 'control', 'ask', 'settings'];

let settings = {};
let systemState = { media: null, battery: null, network: null, brightness: null };
let latestClip = '';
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
 * means most of it is empty and must not swallow clicks. While collapsed the target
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

/* ----------------------------------------------------------------- Pages */

const dotsHost = el('dots');

function buildDots() {
  fill(
    dotsHost,
    PAGES.map((name) => {
      const dot = html('button', 'dot');
      dot.dataset.page = name;
      dot.title = name[0].toUpperCase() + name.slice(1);
      dot.setAttribute('aria-label', dot.title);
      dot.addEventListener('click', () => selectPage(name));
      return dot;
    })
  );
}

function selectPage(name) {
  const from = PAGES.indexOf(activePage);
  const to = PAGES.indexOf(name);
  if (to === -1) return;

  // The incoming page enters from the side it sits on, so the movement and the dots
  // agree about which way the deck went.
  const forward = to > from;
  activePage = name;

  for (const section of document.querySelectorAll('.page')) {
    const isTarget = section.id === `page-${name}`;
    if (isTarget) {
      section.style.setProperty('--from', forward ? '26px' : '-26px');
      // Force the start position to apply before the class flips it back to zero.
      void section.offsetWidth;
    }
    section.classList.toggle('on', isTarget);
    if (!isTarget) section.style.setProperty('--from', forward ? '-26px' : '26px');
  }

  for (const dot of dotsHost.children) dot.classList.toggle('on', dot.dataset.page === name);
  el('top-page').textContent = el(`page-${name}`)?.dataset.title || name;
  pages[name]?.draw?.();
}

function step(delta) {
  const index = (PAGES.indexOf(activePage) + delta + PAGES.length) % PAGES.length;
  selectPage(PAGES[index]);
}

el('arrow-left').addEventListener('click', () => step(-1));
el('arrow-right').addEventListener('click', () => step(1));

/* The wheel pages too, which is the gesture a row of dots invites. */
let wheelLock = 0;
el('content').addEventListener('wheel', (event) => {
  // Vertical scrolling inside a list has to keep working, so only a clearly
  // horizontal gesture pages.
  if (Math.abs(event.deltaX) < Math.abs(event.deltaY)) return;
  const now = Date.now();
  if (now - wheelLock < 420) return;
  wheelLock = now;
  step(event.deltaX > 0 ? 1 : -1);
});

document.addEventListener('keydown', (event) => {
  if (!panel.classList.contains('open')) return;
  const typing = ['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName);
  if (typing) {
    if (event.key === 'Escape') document.activeElement.blur();
    return;
  }
  if (event.key === 'ArrowRight') step(1);
  if (event.key === 'ArrowLeft') step(-1);
  if (event.key === 'Escape') {
    pinned = false;
    collapse();
  }
});

/* -------------------------------------------------------------- Settings */

function applySettings(next) {
  settings = next || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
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
  const use24h = settings.clock24h !== false;

  document.documentElement.dataset.hour = isDarkHour(now) ? 'dark' : 'day';

  el('pill-clock').textContent = clockText(now, use24h, false);
  el('home-clock').textContent = clockText(now, use24h, settings.showSeconds);
  el('home-day').textContent = dayText(now);
  el('top-time').textContent = clockText(now, use24h, false);
  el('top-date').textContent = `${partOfDay(now)} \u00B7 ${dayText(now)}`;
  el('top-moon').textContent = moon.glyph;
  el('pill-moon').textContent = moon.glyph;

  const media = systemState.media;
  const playing = !!(media && media.playing && media.title);
  el('pill-eq').hidden = !media || !media.title;
  el('pill-eq').classList.toggle('paused', !playing);
  el('pill-note').textContent = media && media.title ? media.title : '';
  el('peek-eq').classList.toggle('paused', !playing);
  el('home-track').textContent = media && media.title ? media.title : 'Nothing playing';
  el('home-artist').textContent = (media && media.artist) || '\u2014';

  const battery = systemState.battery;
  el('pill-batt').textContent = battery ? `${battery.percent}%` : '';
  el('chip-batt-text').textContent = battery
    ? `${battery.percent}%${battery.charging ? ' \u26A1' : ''}`
    : 'AC';
  el('chip-batt').classList.toggle('alert', !!battery && !battery.charging && battery.percent <= 20);

  drawWater();

  if (pages.focus?.isRunning?.() && !(media && media.title)) {
    el('pill-note').textContent = pages.focus.label();
  }

  if (settings.wideHome) drawWideColumn(battery, systemState.network);
}

/** Only drawn when the third column is on screen; otherwise it is wasted work. */
function drawWideColumn(battery, network) {
  el('home-focus').textContent = pages.focus?.label?.() || '--:--';
  el('home-focus-sub').textContent = pages.focus?.isRunning?.() ? 'Running' : 'Not running';

  const lines = [];
  lines.push(battery ? `Battery ${battery.percent}%${battery.charging ? ', charging' : ''}` : 'On mains power');
  lines.push(network && network.online ? `Online via ${network.kind}` : 'Offline');
  if (typeof systemState.brightness === 'number') lines.push(`Brightness ${systemState.brightness}%`);
  fill(el('home-system'), lines.map((line) => html('div', null, line)));

  el('home-clip').textContent = latestClip
    ? latestClip.replace(/\s+/g, ' ').trim().slice(0, 60) || '(whitespace)'
    : 'Nothing yet';
}

function drawWater() {
  const goal = Math.max(1, settings.waterGoal || 8);
  const count = dailyPage.waterToday(settings);
  el('water-count').textContent = `${count} / ${goal}`;
  fill(el('water-ring'), [ring(count / goal, 44, 5)]);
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
  const temperature = html('div', 'display', `${result.temperature}\u00B0`);
  temperature.style.fontSize = '26px';
  fill(el('home-weather-body'), [
    temperature,
    html('div', 'muted', `${result.condition}, feels like ${result.feelsLike}\u00B0`),
    html('div', 'faint', settings.weatherPlace || ''),
  ]);
  el('chip-weather').hidden = false;
  el('chip-weather-text').textContent = `${result.temperature}\u00B0`;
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
  el('prayer-next').textContent = next ? `${next.name} at ${next.time}` : '\u2014';
}

/* ------------------------------------------------------------------ Drop */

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

buildDots();
selectPage('home');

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

setInterval(() => {
  refreshWeather();
  refreshPrayer();
}, 15 * 60 * 1000);
