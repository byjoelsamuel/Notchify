import { el, html, fill, mmss, hmsms, icon, PATHS } from '../util.js';

/**
 * Focus: a countdown, a Pomodoro cycle and a stopwatch behind one face.
 *
 * All three are the same thing on screen and differ only in which way the number
 * moves and what happens when it lands, so they share the readout and the block
 * scale. Elapsed time is held as a wall-clock start plus an accumulated total rather
 * than a tick count, so a dropped frame or a sleeping machine cannot lose minutes.
 */

const MODES = ['Timer', 'Pomodoro', 'Stopwatch'];

/** The scale runs to an hour. Twenty blocks puts each one at three minutes, which is
 *  fine enough to set a useful length and coarse enough to hit with a mouse. */
const BLOCKS = 20;
const BLOCK_MINUTES = 3;

export function mount(ctx) {
  const page = el('page-focus');
  let mode = 0;
  let running = false;
  let startedAt = 0;
  let accumulated = 0;
  let target = 25 * 60 * 1000;
  let phase = 'work';
  let completed = 0;

  /* --------------------------------------------------------------- Header */

  const modeRow = html('div', 'row');
  modeRow.style.gap = '4px';
  const modeButtons = MODES.map((name, index) => {
    const button = html('button', 'btn');
    button.textContent = name;
    button.addEventListener('click', () => {
      mode = index;
      reset();
      draw();
    });
    return button;
  });
  fill(modeRow, modeButtons);

  const startButton = html('button', 'btn on');
  startButton.style.cssText = 'padding:7px 22px;font-weight:700';
  startButton.addEventListener('click', () => (running ? pause() : start()));

  const resetButton = html('button', 'icon-btn');
  resetButton.append(icon(PATHS.reset));
  resetButton.title = 'Reset';
  resetButton.addEventListener('click', () => {
    reset();
    draw();
  });

  const header = html('div', 'row');
  header.style.cssText = 'gap:8px;margin-bottom:12px';
  const spacer = html('div');
  spacer.style.flex = '1';
  fill(header, [modeRow, spacer, resetButton, startButton]);

  /* ---------------------------------------------------------- Block scale */

  const scaleTicks = html('div');
  scaleTicks.style.cssText =
    'display:grid;grid-template-columns:repeat(4,1fr);font-size:9.5px;color:var(--ice-faint);' +
    'font-weight:700;margin-bottom:5px';
  for (const minutes of [15, 30, 45, 60]) {
    const tick = html('div', null, String(minutes));
    tick.style.textAlign = 'right';
    scaleTicks.append(tick);
  }

  const blockRow = html('div');
  blockRow.style.cssText = `display:grid;grid-template-columns:repeat(${BLOCKS},1fr);gap:3px`;
  const blocks = [];
  for (let i = 0; i < BLOCKS; i++) {
    const block = html('button');
    block.style.cssText =
      'height:30px;border:none;border-radius:4px;cursor:pointer;padding:0;' +
      'background:rgba(255,255,255,.07);transition:background .18s var(--ease-in-out),transform .18s var(--ease-snap)';
    const minutes = (i + 1) * BLOCK_MINUTES;
    block.title = `${minutes} minutes`;
    block.addEventListener('click', () => {
      // Setting a length from the scale only makes sense for the two countdowns.
      if (mode === 2) return;
      target = minutes * 60 * 1000;
      accumulated = 0;
      startedAt = running ? Date.now() : 0;
      draw();
    });
    blocks.push(block);
    blockRow.append(block);
  }

  const scale = html('div');
  scale.style.marginBottom = '14px';
  fill(scale, [scaleTicks, blockRow]);

  /* -------------------------------------------------------------- Readout */

  const readout = html('div', 'display');
  readout.style.cssText = 'font-size:46px;line-height:1;letter-spacing:-.04em;color:var(--accent)';
  const phaseLabel = html('div', 'title');
  phaseLabel.style.marginTop = '4px';

  const readoutBlock = html('div');
  readoutBlock.style.cssText = 'flex:none;min-width:150px';
  fill(readoutBlock, [readout, phaseLabel]);

  /* ------------------------------------------------------ Pomodoro fields */

  function stepper(label, key, choices, suffix) {
    const wrap = html('div');
    const name = html('div', 'label', label);
    const value = html('button', 'btn');
    value.style.cssText = 'margin-top:5px;padding:5px 12px;font-size:12px';
    value.addEventListener('click', () => {
      const current = ctx.settings()[key];
      const index = choices.indexOf(current);
      const next = choices[(index + 1) % choices.length];
      ctx.save({ [key]: next }).then(() => ctx.refresh());
    });
    fill(wrap, [name, value]);
    return { wrap, value, key, suffix };
  }

  const fields = [
    stepper('Short break', 'pomodoroBreak', [3, 5, 8, 10, 15], 'm'),
    stepper('Long break', 'pomodoroLongBreak', [10, 15, 20, 30], 'm'),
    stepper('Per long break', 'pomodoroCycles', [2, 3, 4, 5, 6], ''),
  ];

  const doneWrap = html('div');
  const doneLabel = html('div', 'label', 'Done today');
  const doneValue = html('div', 'display');
  doneValue.style.cssText = 'font-size:19px;margin-top:6px';
  fill(doneWrap, [doneLabel, doneValue]);

  const fieldRow = html('div', 'row');
  fieldRow.style.cssText = 'gap:22px;flex:1';
  fill(fieldRow, [...fields.map((f) => f.wrap), doneWrap]);

  const lower = html('div', 'row');
  lower.style.cssText = 'gap:26px;align-items:flex-start';
  fill(lower, [readoutBlock, fieldRow]);

  fill(page, [header, scale, lower]);

  /* ----------------------------------------------------------- Mechanics */

  function elapsed() {
    return accumulated + (running ? Date.now() - startedAt : 0);
  }

  function remaining() {
    return Math.max(0, target - elapsed());
  }

  function phaseLength() {
    const s = ctx.settings();
    if (phase === 'work') return (s.pomodoroWork || 25) * 60000;
    if (phase === 'long') return (s.pomodoroLongBreak || 15) * 60000;
    return (s.pomodoroBreak || 5) * 60000;
  }

  function start() {
    if (mode === 1 && accumulated === 0) target = phaseLength();
    running = true;
    startedAt = Date.now();
    draw();
  }

  function pause() {
    accumulated = elapsed();
    running = false;
    draw();
  }

  function reset() {
    running = false;
    accumulated = 0;
    startedAt = 0;
    if (mode === 1) {
      phase = 'work';
      completed = 0;
      target = phaseLength();
    }
  }

  /** Pomodoro advances itself: work, short break, and a long break on the cycle. */
  function advance() {
    const s = ctx.settings();
    if (phase === 'work') {
      completed += 1;
      phase = completed % (s.pomodoroCycles || 4) === 0 ? 'long' : 'short';
    } else {
      phase = 'work';
    }
    accumulated = 0;
    startedAt = Date.now();
    target = phaseLength();
    ctx.notify(phase === 'work' ? 'Back to work' : 'Break time', `${completed} done`);
  }

  function draw() {
    for (const [index, button] of modeButtons.entries()) {
      button.classList.toggle('on', index === mode);
    }
    startButton.textContent = running ? 'Pause' : 'Start';

    const stopwatch = mode === 2;
    scale.style.opacity = stopwatch ? '0.3' : '1';
    scale.style.pointerEvents = stopwatch ? 'none' : 'auto';
    fieldRow.style.opacity = mode === 1 ? '1' : '0.35';
    fieldRow.style.pointerEvents = mode === 1 ? 'auto' : 'none';

    for (const field of fields) {
      const value = ctx.settings()[field.key];
      field.value.textContent = `${value}${field.suffix}`;
    }
    doneValue.textContent = String(completed);

    if (stopwatch) {
      readout.textContent = hmsms(elapsed());
      phaseLabel.textContent = running ? 'Running' : 'Stopped';
      paintBlocks((elapsed() % 60000) / 60000, false);
      return;
    }

    const left = remaining();
    readout.textContent = mmss(left);
    if (mode === 1) {
      phaseLabel.textContent =
        phase === 'work' ? 'Focus' : phase === 'long' ? 'Long break' : 'Break';
    } else {
      phaseLabel.textContent = running ? 'Counting down' : 'Ready';
    }

    // While stopped the scale shows the length that is set; while running it drains,
    // so the row doubles as the progress bar.
    const fraction = running ? left / target : target / (BLOCKS * BLOCK_MINUTES * 60000);
    paintBlocks(fraction, mode === 1 && phase !== 'work');
  }

  function paintBlocks(fraction, isBreak) {
    const lit = Math.ceil(Math.max(0, Math.min(1, fraction)) * BLOCKS);
    const colour = isBreak ? 'var(--good)' : 'var(--accent)';
    for (const [index, block] of blocks.entries()) {
      const on = index < lit;
      block.style.background = on ? colour : 'rgba(255,255,255,.07)';
      block.style.transform = on ? 'scaleY(1)' : 'scaleY(.72)';
    }
  }

  function tick() {
    if (!running) return;
    if (mode !== 2 && remaining() === 0) {
      if (mode === 1) {
        advance();
      } else {
        running = false;
        accumulated = target;
        ctx.notify('Timer finished', mmss(target));
      }
    }
    draw();
  }

  draw();
  return {
    tick,
    draw,
    isRunning: () => running,
    label: () => (mode === 2 ? hmsms(elapsed()) : mmss(remaining())),
  };
}
