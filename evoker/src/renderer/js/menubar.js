import { el, html, fill, icon, PATHS, clockText, shortDay, pad } from './util.js';

/**
 * The menu bar.
 *
 * The left half is the focused window's application and two menus that act on it; the
 * right half is status items that open popovers. The middle is left alone, because the
 * notch lives there.
 *
 * Only one popover is open at a time, and the window is grown to hold it and shrunk
 * again afterwards, so an idle bar is a 28-pixel strip rather than a full-height
 * window sitting invisibly over the desktop.
 */

const api = window.evoker;
const bar = el('bar');
const popHost = el('popovers');

let settings = {};
let state = { media: null, battery: null, network: null, brightness: null };
let apps = [];
let focused = null;
let open = null;
let measuredAt = 0;

const ZONES = [
  ['left', 'Left half'],
  ['right', 'Right half'],
  ['top-left', 'Top left'],
  ['top-right', 'Top right'],
  ['bottom-left', 'Bottom left'],
  ['bottom-right', 'Bottom right'],
  ['third-left', 'Left third'],
  ['third-centre', 'Centre third'],
  ['third-right', 'Right third'],
  ['two-thirds-left', 'Left two thirds'],
  ['two-thirds-right', 'Right two thirds'],
  ['centre', 'Centred'],
  ['full', 'Fill screen'],
];

/* -------------------------------------------------------------- Popovers */

function closePopover() {
  if (!open) return;
  open = null;
  popHost.replaceChildren();
  for (const b of document.querySelectorAll('.menu-title, .status')) b.classList.remove('open');
  api.bar.open(false);
  report();
}

/**
 * Anchor a popover under the item that opened it, kept inside the screen.
 *
 * The window has to grow before the popover can be measured, so the sequence is: ask
 * for the height, draw, then place.
 */
function openPopover(name, anchor, build) {
  if (open === name) {
    closePopover();
    return;
  }
  closePopover();
  open = name;
  anchor.classList.add('open');
  api.bar.open(true);

  const pop = html('div', 'pop glass');
  build(pop);
  popHost.append(pop);

  const box = anchor.getBoundingClientRect();
  const width = pop.offsetWidth;
  let left = box.left + box.width / 2 - width / 2;
  left = Math.max(6, Math.min(window.innerWidth - width - 6, left));
  pop.style.left = `${Math.round(left)}px`;
  report();
}

document.addEventListener('mousedown', (event) => {
  if (!open) return;
  if (event.target.closest('.pop') || event.target.closest('.menu-title') || event.target.closest('.status')) return;
  closePopover();
});

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') closePopover();
});

/* ------------------------------------------------------------ Left menus */

el('m-window').addEventListener('click', (e) =>
  openPopover('window', e.currentTarget, (pop) => {
    pop.style.minWidth = '230px';
    if (!apps.length) {
      pop.append(html('div', 'faint', 'Nothing open'));
      return;
    }
    for (const app of apps.slice(0, 12)) {
      const item = html('button', 'pop-item');
      item.textContent = app.title || app.name;
      if (focused && app.id === focused.id) item.classList.add('on');
      item.addEventListener('click', () => {
        api.windows.focus(app.id);
        focused = app;
        closePopover();
        draw();
      });
      pop.append(item);
    }
  })
);

el('m-arrange').addEventListener('click', (e) =>
  openPopover('arrange', e.currentTarget, (pop) => {
    pop.style.minWidth = '180px';
    const target = focused || apps[0];
    if (!target) {
      pop.append(html('div', 'faint', 'Nothing to arrange'));
      return;
    }
    const label = html('div', 'pop-label', target.name);
    pop.append(label);
    for (const [zone, name] of ZONES) {
      const item = html('button', 'pop-item');
      item.textContent = name;
      item.addEventListener('click', () => {
        api.windows.arrange(target.hwnd, zone);
        closePopover();
      });
      pop.append(item);
    }
  })
);

/* ------------------------------------------------------- Control Centre */

function sliderRow(iconPath, value, onInput) {
  const row = html('div', 'slider-row');
  const range = document.createElement('input');
  range.type = 'range';
  range.className = 'sl';
  range.min = '0';
  range.max = '100';
  range.value = String(value);
  range.addEventListener('input', () => onInput(Number(range.value)));
  fill(row, [icon(iconPath, 15), range]);
  return row;
}

function toggleTile(label, iconPath, on, onClick) {
  const tile = html('button', `tile-btn${on ? ' on' : ''}`);
  tile.append(icon(iconPath, 16), html('div', null, label));
  tile.addEventListener('click', onClick);
  return tile;
}

el('s-control').addEventListener('click', (e) =>
  openPopover('control', e.currentTarget, (pop) => {
    pop.style.minWidth = '258px';

    pop.append(html('div', 'pop-label', 'Brightness'));
    pop.append(
      sliderRow(PATHS.sun, state.brightness == null ? 70 : state.brightness, (v) =>
        api.brightness(v)
      )
    );

    pop.append(html('div', 'pop-label', 'Volume'));
    // Windows exposes no readable master level without COM, so the slider starts in
    // the middle and sends the difference as media-key steps rather than an absolute.
    const vol = sliderRow(PATHS.speaker, 50, () => {});
    const range = vol.querySelector('input');
    let last = 50;
    range.addEventListener('input', () => {
      const delta = Number(range.value) - last;
      last = Number(range.value);
      if (delta) api.volume(delta > 0 ? 2 : -2);
    });
    pop.append(vol);

    const grid = html('div');
    grid.style.cssText = 'display:grid;grid-template-columns:1fr 1fr;gap:7px;margin-top:11px';
    grid.append(
      toggleTile('Dock', PATHS.grid, settings.showDock, () =>
        api.settings.set({ showDock: !settings.showDock })
      ),
      toggleTile('Quiet', PATHS.moonIcon, settings.quietMode, () =>
        api.settings.set({ quietMode: !settings.quietMode })
      ),
      toggleTile('Widgets', PATHS.copy, (settings.widgetsOn || []).length > 0, () =>
        api.settings.set({
          widgetsOn: (settings.widgetsOn || []).length ? [] : ['clock', 'weather', 'greeting'],
        })
      ),
      toggleTile('Wide home', PATHS.folder, settings.wideHome, () =>
        api.settings.set({ wideHome: !settings.wideHome })
      )
    );
    pop.append(grid);
  })
);

/* ---------------------------------------------------- Status: the others */

el('s-media').addEventListener('click', (e) =>
  openPopover('media', e.currentTarget, (pop) => {
    pop.style.minWidth = '234px';
    const media = state.media;
    if (!media || !media.title) {
      pop.append(html('div', 'faint', 'Nothing playing'));
      return;
    }
    const title = html('div', 'display', media.title);
    title.style.cssText = 'font-size:14px;line-height:1.3';
    const artist = html('div', 'muted', media.artist || '');
    artist.style.cssText = 'font-size:11.5px;margin-top:2px';

    const controls = html('div', 'row');
    controls.style.cssText = 'gap:4px;margin-top:11px;justify-content:center';
    for (const [path, command] of [
      [PATHS.prev, 'previous'],
      [media.playing ? PATHS.pause : PATHS.play, 'playpause'],
      [PATHS.next, 'next'],
    ]) {
      const button = html('button', 'icon-btn');
      button.append(icon(path, 16));
      button.addEventListener('click', () => api.media(command));
      controls.append(button);
    }
    fill(pop, [title, artist, controls]);
  })
);

el('s-batt').addEventListener('click', (e) =>
  openPopover('batt', e.currentTarget, (pop) => {
    const battery = state.battery;
    pop.append(html('div', 'pop-label', 'Battery'));
    if (!battery) {
      pop.append(html('div', 'faint', 'No battery'));
      return;
    }
    const big = html('div', 'display', `${battery.percent}%`);
    big.style.fontSize = '26px';
    const note = html('div', 'muted', battery.charging ? 'Charging' : 'On battery');
    note.style.cssText = 'font-size:11.5px;margin-top:3px';
    fill(pop, [html('div', 'pop-label', 'Battery'), big, note]);
  })
);

el('s-net').addEventListener('click', (e) =>
  openPopover('net', e.currentTarget, (pop) => {
    const net = state.network;
    const name = html('div', 'display', net && net.name ? net.name : 'Not connected');
    name.style.fontSize = '14px';
    const note = html('div', 'muted', net && net.type ? net.type : '');
    note.style.cssText = 'font-size:11.5px;margin-top:3px';
    fill(pop, [html('div', 'pop-label', 'Network'), name, note]);
  })
);

el('s-clock').addEventListener('click', (e) =>
  openPopover('clock', e.currentTarget, (pop) => {
    pop.style.minWidth = '216px';
    const now = new Date();
    const caption = html('div', 'display',
      now.toLocaleDateString('en-GB', { month: 'long', year: 'numeric' }));
    caption.style.cssText = 'font-size:14px;margin-bottom:9px';

    const grid = html('div');
    grid.style.cssText = 'display:grid;grid-template-columns:repeat(7,1fr);gap:2px';
    for (const day of ['S', 'M', 'T', 'W', 'T', 'F', 'S']) {
      const cell = html('div', 'pop-label', day);
      cell.style.cssText = 'text-align:center;margin:0 0 4px';
      grid.append(cell);
    }
    const first = new Date(now.getFullYear(), now.getMonth(), 1).getDay();
    const length = new Date(now.getFullYear(), now.getMonth() + 1, 0).getDate();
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

    const tasks = (settings.tasks || []).filter((t) => !t.done).slice(0, 3);
    const parts = [caption, grid];
    if (tasks.length) {
      const label = html('div', 'pop-label', 'Open tasks');
      label.style.marginTop = '11px';
      parts.push(label);
      for (const task of tasks) {
        const row = html('div', 'muted', task.text);
        row.style.cssText =
          'font-size:11.5px;padding:2px 0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
        parts.push(row);
      }
    }
    fill(pop, parts);
  })
);

/* ------------------------------------------------------------ Hit region */

/**
 * The bar is click-through except over something drawn.
 *
 * With a popover open the whole window must stay solid, otherwise the first click
 * inside it would fall to the desktop and dismiss it.
 */
function report() {
  if (open) {
    api.setSolid('bar', true);
    return;
  }
  api.setSolid('bar', hovering);
}

let hovering = false;

document.addEventListener('mousemove', (event) => {
  if (open) return;
  const target = document.elementFromPoint(event.clientX, event.clientY);
  const over = Boolean(target && target.closest('.menu-title, .status'));
  if (over === hovering) return;
  hovering = over;
  report();
});

document.addEventListener('mouseleave', () => {
  if (open) return;
  hovering = false;
  report();
});

/* ------------------------------------------------------------------ Draw */

function mediaPosition() {
  const media = state.media;
  if (!media) return 0;
  const base = media.position || 0;
  if (!media.playing) return base;
  return Math.min(media.duration || 0, base + (Date.now() - measuredAt));
}

function draw() {
  const now = new Date();

  el('m-app').textContent = focused ? focused.name : 'Desktop';

  const media = state.media;
  const mediaButton = el('s-media');
  if (media && media.title) {
    mediaButton.replaceChildren(icon(PATHS.note, 14), html('span', null, media.title));
    mediaButton.hidden = false;
  } else {
    mediaButton.hidden = true;
  }

  el('s-net').replaceChildren(icon(PATHS.wifi, 15));

  const battery = state.battery;
  const battParts = [html('span', null, battery ? `${battery.percent}%` : 'AC')];
  if (battery && battery.charging) battParts.push(icon(PATHS.bolt, 13));
  el('s-batt').replaceChildren(...battParts);

  el('s-control').replaceChildren(icon(PATHS.grid, 15));

  el('s-clock').textContent = `${shortDay(now)} ${pad(now.getDate())} ${clockText(
    now,
    settings.clock24h !== false,
    false
  )}`;
}

/* ------------------------------------------------------------------ Data */

api.onSettings((next) => {
  settings = next || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
  document.documentElement.dataset.bar = settings.barStyle || 'classic';
  bar.style.display = settings.showMenubar === false ? 'none' : 'flex';
  draw();
});

api.onState((next) => {
  const previous = state.media;
  state = next || state;
  const media = state.media;
  if (!previous || !media || previous.title !== media.title || previous.position !== media.position) {
    measuredAt = Date.now();
  }
  draw();
});

async function refresh() {
  apps = await api.windows.list();
  if (focused && !apps.some((a) => a.id === focused.id)) focused = null;
  if (!focused && apps.length) focused = apps[0];
  draw();
}

api.settings.get().then((loaded) => {
  settings = loaded || {};
  document.documentElement.style.setProperty('--blue', settings.accent || '#2f6bff');
  document.documentElement.dataset.bar = settings.barStyle || 'classic';
  bar.style.display = settings.showMenubar === false ? 'none' : 'flex';
  draw();
  refresh();
});

setInterval(draw, 1000);
// The window list is only needed for the two left menus, so it can be slow.
setInterval(() => {
  if (!open) refresh();
}, 4000);
void mediaPosition;
