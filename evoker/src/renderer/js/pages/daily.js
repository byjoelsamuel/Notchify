import { el, html, fill, bytes, todayKey, icon, PATHS } from '../util.js';

/**
 * Daily: tasks, calendar, clipboard and shelf, behind one row of sub-tabs.
 *
 * Four small tools rather than one, but they share a frame because each on its own
 * would not justify a tab in the rail. Nothing here reaches the disk except the shelf,
 * and nothing leaves the machine.
 */

const SECTIONS = ['Tasks', 'Calendar', 'Clipboard', 'Shelf'];

export function mount(ctx) {
  const page = el('page-daily');
  let section = 0;
  let clips = [];

  const tabRow = html('div', 'row');
  tabRow.style.cssText = 'gap:4px;margin-bottom:12px';
  const tabs = SECTIONS.map((name, index) => {
    const button = html('button', 'btn');
    button.append(html('span', null, name));
    button.addEventListener('click', () => {
      section = index;
      draw();
    });
    return button;
  });
  fill(tabRow, tabs);

  const host = html('div', 'scroll');
  host.style.cssText = 'height:324px;padding-right:4px';

  /**
   * The task field is built once and reused.
   *
   * Rebuilding it inside draw would destroy and replace the focused element on every
   * keystroke-triggered redraw, so the first Enter would add a task and then quietly
   * drop focus, and the second would go nowhere.
   */
  const taskInput = html('input');
  taskInput.type = 'text';
  taskInput.placeholder = 'Add a task, then Enter';
  taskInput.style.marginBottom = '10px';
  taskInput.addEventListener('focus', () => ctx.textFocus(true));
  taskInput.addEventListener('blur', () => ctx.textFocus(false));
  taskInput.addEventListener('keydown', async (event) => {
    if (event.key !== 'Enter') return;
    const text = taskInput.value.trim();
    if (!text) return;
    taskInput.value = '';
    const tasks = ctx.settings().tasks || [];
    await ctx.save({ tasks: [{ id: `${Date.now()}`, text, done: false }, ...tasks] });
    await ctx.refresh();
    taskInput.focus();
  });

  fill(page, [tabRow, host]);

  /* ----------------------------------------------------------------- Tasks */

  function drawTasks() {
    const tasks = ctx.settings().tasks || [];

    const rows = tasks.map((task) => {
      const row = html('div', 'card row');
      row.style.cssText = 'margin-bottom:6px;gap:9px;padding:8px 11px';
      if (task.done) row.style.borderLeftColor = 'var(--good)';

      const box = html('button', 'icon-btn');
      box.style.cssText =
        'width:22px;height:22px;flex:none;border:1px solid rgba(147,164,204,.3);' +
        'border-radius:0;transform:skewX(-9deg)';
      if (task.done) {
        box.append(icon(PATHS.check, 14));
        box.style.color = 'var(--good)';
      }
      box.title = task.done ? 'Mark as not done' : 'Mark as done';
      box.addEventListener('click', () =>
        ctx
          .save({ tasks: tasks.map((t) => (t.id === task.id ? { ...t, done: !t.done } : t)) })
          .then(() => ctx.refresh())
      );

      const text = html('div', null, task.text);
      text.style.cssText = `flex:1;font-size:12.5px;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;${
        task.done ? 'opacity:.45;text-decoration:line-through' : ''
      }`;

      const remove = html('button', 'icon-btn');
      remove.style.cssText = 'width:24px;height:24px;flex:none';
      remove.append(icon(PATHS.trash, 13));
      remove.title = 'Delete';
      remove.addEventListener('click', () =>
        ctx.save({ tasks: tasks.filter((t) => t.id !== task.id) }).then(() => ctx.refresh())
      );

      fill(row, [box, text, remove]);
      return row;
    });

    const list = html('div', 'stagger');
    fill(list, rows.length ? rows : [html('div', 'empty', 'Nothing to do')]);
    fill(host, [taskInput, list]);
  }

  /* -------------------------------------------------------------- Calendar */

  function drawCalendar() {
    const now = new Date();
    const year = now.getFullYear();
    const month = now.getMonth();
    const first = new Date(year, month, 1).getDay();
    const length = new Date(year, month + 1, 0).getDate();

    const headings = ['S', 'M', 'T', 'W', 'T', 'F', 'S'].map((d) => {
      const cell = html('div', 'label', d);
      cell.style.textAlign = 'center';
      return cell;
    });

    const cells = [];
    for (let i = 0; i < first; i++) cells.push(html('div'));
    for (let day = 1; day <= length; day++) {
      const cell = html('div', null, String(day));
      const isToday = day === now.getDate();
      cell.style.cssText = `text-align:center;font-size:12px;padding:6px 0;font-variant-numeric:tabular-nums;${
        isToday
          ? 'background:var(--accent);color:var(--void);font-weight:800;clip-path:polygon(5px 0,100% 0,calc(100% - 5px) 100%,0 100%)'
          : 'color:var(--ice-dim)'
      }`;
      cells.push(cell);
    }

    const grid = html('div');
    grid.style.cssText = 'display:grid;grid-template-columns:repeat(7,1fr);gap:3px';
    fill(grid, [...headings, ...cells]);

    const caption = html('div', 'title', now.toLocaleDateString('en-GB', { month: 'long', year: 'numeric' }));
    caption.style.marginBottom = '10px';

    const moon = ctx.moon();
    const note = html('div', 'card');
    note.style.marginTop = '12px';
    const noteTitle = html('div', 'label', 'Moon');
    const noteText = html('div', null, moon.fullIn === 0 ? `${moon.name} tonight` : `${moon.name} — full in ${moon.fullIn} days`);
    noteText.style.cssText = 'font-size:12.5px;margin-top:4px';
    fill(note, [noteTitle, noteText]);

    fill(host, [caption, grid, note]);
  }

  /* ------------------------------------------------------------- Clipboard */

  function drawClipboard() {
    const rows = clips.map((clip) => {
      const row = html('div', 'card');
      row.style.cssText = 'margin-bottom:6px;padding:8px 11px;cursor:pointer';
      const preview = clip.text.replace(/\s+/g, ' ').trim().slice(0, 96);
      const text = html('div', null, preview || '(whitespace)');
      text.style.cssText =
        'font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
      const meta = html('div', 'faint', `${clip.text.length} characters`);
      meta.style.cssText = 'font-size:9.5px;margin-top:3px;letter-spacing:.08em;text-transform:uppercase';
      fill(row, [text, meta]);
      row.title = 'Click to copy back';
      row.addEventListener('click', () => {
        ctx.api.clipboard.write(clip.text);
        ctx.notify('Copied', preview.slice(0, 40));
      });
      return row;
    });

    const clear = html('button', 'btn');
    clear.append(html('span', null, 'Clear history'));
    clear.style.marginBottom = '10px';
    clear.addEventListener('click', () => ctx.api.clipboard.clear());

    const list = html('div', 'stagger');
    fill(list, rows.length ? rows : [html('div', 'empty', 'Nothing copied yet')]);
    fill(host, [clear, list]);
  }

  /* ----------------------------------------------------------------- Shelf */

  function drawShelf() {
    const shelf = ctx.settings().shelf || [];

    const add = html('button', 'btn');
    add.append(html('span', null, 'Add files'));
    add.style.marginBottom = '10px';
    add.addEventListener('click', () => ctx.api.shelf.pick().then(() => ctx.refresh()));

    const hint = html('div', 'faint', 'or drop files onto the panel');
    hint.style.cssText = 'font-size:10px;margin:-4px 0 10px;letter-spacing:.07em';

    const rows = shelf.map((file) => {
      const row = html('div', 'card row');
      row.style.cssText = 'margin-bottom:6px;gap:10px;padding:8px 11px';

      const badge = html('div', null, (file.ext || '?').slice(0, 4).toUpperCase());
      badge.style.cssText =
        'flex:none;width:40px;height:30px;display:grid;place-items:center;background:var(--blue-wash);' +
        'color:var(--blue-hot);font-size:9px;font-weight:800;letter-spacing:.06em;' +
        'clip-path:polygon(5px 0,100% 0,calc(100% - 5px) 100%,0 100%)';

      const text = html('div');
      text.style.cssText = 'flex:1;min-width:0';
      const name = html('div', null, file.name);
      name.style.cssText =
        'font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
      const size = html('div', 'faint', bytes(file.size));
      size.style.cssText = 'font-size:9.5px;margin-top:2px';
      fill(text, [name, size]);

      const open = html('button', 'icon-btn');
      open.style.cssText = 'width:26px;height:26px;flex:none';
      open.append(icon(PATHS.folder, 13));
      open.title = 'Show in folder';
      open.addEventListener('click', (event) => {
        event.stopPropagation();
        ctx.api.shelf.reveal(file.id);
      });

      const remove = html('button', 'icon-btn');
      remove.style.cssText = 'width:26px;height:26px;flex:none';
      remove.append(icon(PATHS.trash, 13));
      remove.title = 'Remove';
      remove.addEventListener('click', (event) => {
        event.stopPropagation();
        ctx.api.shelf.remove(file.id).then(() => ctx.refresh());
      });

      row.style.cursor = 'pointer';
      row.addEventListener('click', () => ctx.api.shelf.open(file.id));
      fill(row, [badge, text, open, remove]);
      return row;
    });

    const list = html('div', 'stagger');
    fill(list, rows.length ? rows : [html('div', 'empty', 'Shelf is empty')]);
    fill(host, [add, hint, list]);
  }

  function draw() {
    for (const [index, button] of tabs.entries()) {
      button.classList.toggle('on', index === section);
    }
    if (section === 0) drawTasks();
    else if (section === 1) drawCalendar();
    else if (section === 2) drawClipboard();
    else drawShelf();
  }

  draw();
  return {
    draw,
    setClips(next) {
      clips = next || [];
      if (section === 2) draw();
    },
    nextTask() {
      const tasks = ctx.settings().tasks || [];
      const open = tasks.find((t) => !t.done);
      return open ? open.text : null;
    },
  };
}

/** Water is kept here because it resets with the date, like everything else daily. */
export function waterToday(settings) {
  const key = todayKey();
  const water = settings.water || { date: '', count: 0 };
  return water.date === key ? water.count : 0;
}

export function addWater(settings, save) {
  const key = todayKey();
  const count = waterToday(settings) + 1;
  save({ water: { date: key, count } });
  return count;
}
