import { el, html, fill } from '../util.js';

/**
 * Stage: snap a chosen window into a region of the screen.
 *
 * Windows Snap works on whatever is focused, which means picking the window first and
 * then the layout, with a drag or a shortcut in between. Here the window is named, so
 * a background window can be placed without bringing it forward.
 *
 * Each layout is drawn rather than labelled. A diagram of a screen with one region
 * filled says what "two thirds left" means faster than the words do.
 */

const ZONES = [
  ['left', [0, 0, 0.5, 1]],
  ['right', [0.5, 0, 0.5, 1]],
  ['two-thirds-left', [0, 0, 2 / 3, 1]],
  ['two-thirds-right', [1 / 3, 0, 2 / 3, 1]],
  ['third-left', [0, 0, 1 / 3, 1]],
  ['third-centre', [1 / 3, 0, 1 / 3, 1]],
  ['third-right', [2 / 3, 0, 1 / 3, 1]],
  ['top-left', [0, 0, 0.5, 0.5]],
  ['top-right', [0.5, 0, 0.5, 0.5]],
  ['bottom-left', [0, 0.5, 0.5, 0.5]],
  ['bottom-right', [0.5, 0.5, 0.5, 0.5]],
  ['centre', [0.16, 0.08, 0.68, 0.84]],
  ['full', [0, 0, 1, 1]],
];

const SVG = 'http://www.w3.org/2000/svg';

/** A miniature screen with the zone filled in. */
function diagram(spec) {
  const w = 46;
  const h = 29;
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', `0 0 ${w} ${h}`);
  svg.setAttribute('width', w);
  svg.setAttribute('height', h);

  const screen = document.createElementNS(SVG, 'rect');
  screen.setAttribute('x', 0.5);
  screen.setAttribute('y', 0.5);
  screen.setAttribute('width', w - 1);
  screen.setAttribute('height', h - 1);
  screen.setAttribute('fill', 'none');
  screen.setAttribute('stroke', 'currentColor');
  screen.setAttribute('stroke-opacity', '0.35');

  const zone = document.createElementNS(SVG, 'rect');
  zone.setAttribute('x', 1.5 + spec[0] * (w - 3));
  zone.setAttribute('y', 1.5 + spec[1] * (h - 3));
  zone.setAttribute('width', Math.max(2, spec[2] * (w - 3)));
  zone.setAttribute('height', Math.max(2, spec[3] * (h - 3)));
  zone.setAttribute('fill', 'currentColor');

  svg.append(screen, zone);
  return svg;
}

export function mount(ctx) {
  const page = el('page-stage');
  let windows = [];
  let selected = null;

  const listHost = html('div', 'scroll');
  listHost.style.cssText = 'height:252px;padding-right:4px';

  const zoneGrid = html('div');
  zoneGrid.style.cssText = 'display:grid;grid-template-columns:repeat(4,1fr);gap:6px;margin-top:8px';

  const hint = html('div', 'faint');
  hint.style.cssText = 'font-size:10px;margin-top:9px;line-height:1.5';

  for (const [name, spec] of ZONES) {
    const button = html('button');
    button.title = name.replace(/-/g, ' ');
    button.style.cssText =
      'background:rgba(255,255,255,.04);border:1px solid rgba(147,164,204,.14);color:var(--ice-faint);' +
      'padding:6px 0;cursor:pointer;display:grid;place-items:center;transition:all .14s var(--ease-in-out)';
    button.append(diagram(spec));
    button.addEventListener('mouseenter', () => {
      button.style.borderColor = 'var(--accent)';
      button.style.color = 'var(--accent)';
    });
    button.addEventListener('mouseleave', () => {
      button.style.borderColor = 'rgba(147,164,204,.14)';
      button.style.color = 'var(--ice-faint)';
    });
    button.addEventListener('click', async () => {
      if (!selected) {
        hint.textContent = 'Pick a window on the left first.';
        return;
      }
      const ok = await ctx.api.windows.arrange(selected.hwnd, name);
      hint.textContent = ok
        ? `${selected.name} moved to ${name.replace(/-/g, ' ')}.`
        : 'Windows refused the move. Some windows will not be resized.';
    });
    zoneGrid.append(button);
  }

  const tileRow = html('div', 'row');
  tileRow.style.cssText = 'gap:5px;margin-top:10px;flex-wrap:wrap';
  for (const [label, count] of [['Tile 2', 2], ['Tile 3', 3], ['Tile 4', 4]]) {
    const button = html('button', 'btn');
    button.append(html('span', null, label));
    button.title = `Lay the first ${count} windows out together`;
    button.addEventListener('click', async () => {
      const chosen = windows.slice(0, count).map((w) => w.hwnd);
      if (chosen.length < count) {
        hint.textContent = `Only ${chosen.length} window${chosen.length === 1 ? '' : 's'} to arrange.`;
        return;
      }
      await ctx.api.windows.tile(chosen);
      hint.textContent = `Arranged ${count} windows.`;
    });
    tileRow.append(button);
  }

  const left = html('div');
  left.style.cssText = 'display:flex;flex-direction:column;min-width:0';
  const leftLabel = html('div', 'label', 'Windows');
  leftLabel.style.marginBottom = '8px';
  fill(left, [leftLabel, listHost]);

  const right = html('div');
  right.style.cssText = 'display:flex;flex-direction:column;min-width:0';
  const rightLabel = html('div', 'label', 'Layout');
  fill(right, [rightLabel, zoneGrid, tileRow, hint]);

  const columns = html('div');
  columns.style.cssText = 'display:grid;grid-template-columns:1fr 1fr;gap:16px;height:100%';
  fill(columns, [left, right]);
  fill(page, [columns]);

  function drawList() {
    const rows = windows.map((win) => {
      const row = html('div', 'card row');
      row.style.cssText = 'margin-bottom:5px;padding:7px 10px;gap:9px;cursor:pointer';
      if (selected && selected.hwnd === win.hwnd) {
        row.style.borderLeftWidth = '3px';
        row.style.background = 'var(--blue-wash)';
      }

      const text = html('div');
      text.style.cssText = 'flex:1;min-width:0';
      const name = html('div', null, win.name);
      name.style.cssText = 'font-size:12px;font-weight:700';
      const title = html('div', 'faint', win.title || '');
      title.style.cssText =
        'font-size:9.5px;margin-top:2px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
      fill(text, [name, title]);

      row.addEventListener('click', () => {
        selected = win;
        hint.textContent = `${win.name} selected. Pick a layout.`;
        drawList();
      });
      fill(row, [text]);
      return row;
    });

    fill(listHost, rows.length ? rows : [html('div', 'empty', 'Nothing running')]);
  }

  async function refresh() {
    windows = await ctx.api.windows.list();
    // Keep the selection across a refresh, unless that window has gone.
    if (selected && !windows.some((w) => w.hwnd === selected.hwnd)) selected = null;
    drawList();
  }

  function draw() {
    refresh();
    if (ctx.api.platform !== 'win32') {
      hint.textContent = 'Arranging needs Windows. This list is demo data.';
    }
  }

  draw();
  return { draw };
}
