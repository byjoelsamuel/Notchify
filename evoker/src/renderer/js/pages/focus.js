import { el, html, fill, mmss, hmsms, ring, icon, PATHS } from '../util.js';

/**
 * Focus: a countdown, a Pomodoro cycle and a stopwatch, behind one clock face.
 *
 * All three are the same thing on screen, so they share one ring and one readout and
 * differ only in which direction the number moves and what happens when it lands. The
 * elapsed time is held as a wall-clock start plus an accumulated total rather than a
 * tick count, so a dropped frame or a sleeping machine does not lose minutes.
 */

const MODES = ['Timer', 'Pomodoro', 'Stopwatch'];

export function mount(ctx) {
  const page = el('page-focus');
  let mode = 0;
  let running = false;
  let startedAt = 0;
  let accumulated = 0;
  /** Countdown length for Timer, and the current phase's length for Pomodoro. */
  let target = 25 * 60 * 1000;
  let phase = 'work';
  let completed = 0;

  const ringHost = html('div', 'focus-ring');
  const readout = html('div', 'big');
  readout.style.fontSize = '52px';
  const phaseLabel = html('div', 'title');
  const cycleLabel = html('div', 'faint');
  cycleLabel.style.fontSize = '10px';

  const modeRow = html('div', 'row');
  modeRow.style.gap = '4px';
  const modeButtons = MODES.map((name, index) => {
    const button = html('button', 'btn');
    button.append(html('span', null, name));
    button.addEventListener('click', () => {
      mode = index;
      reset();
      draw();
    });
    return button;
  });
  fill(modeRow, modeButtons);

  const playButton = html('button', 'icon-btn');
  playButton.addEventListener('click', () => (running ? pause() : start()));
  const resetButton = html('button', 'icon-btn');
  resetButton.append(icon(PATHS.reset));
  resetButton.addEventListener('click', () => {
    reset();
    draw();
  });

  const presetRow = html('div', 'row');
  presetRow.style.gap = '5px';
  const presets = [5, 10, 15, 25, 45, 60];
  fill(
    presetRow,
    presets.map((minutes) => {
      const button = html('button', 'btn');
      button.append(html('span', null, `${minutes}m`));
      button.addEventListener('click', () => {
        mode = 0;
        target = minutes * 60 * 1000;
        reset();
        start();
      });
      return button;
    })
  );

  const controls = html('div', 'row');
  controls.style.gap = '8px';
  fill(controls, [playButton, resetButton]);

  const left = html('div');
  left.style.cssText = 'display:flex;flex-direction:column;align-items:center;gap:10px;flex:none';
  fill(left, [ringHost, controls]);

  const right = html('div');
  right.style.cssText = 'flex:1;display:flex;flex-direction:column;gap:12px;min-width:0';
  fill(right, [phaseLabel, readout, cycleLabel, modeRow, presetRow]);

  const wrap = html('div', 'row');
  wrap.style.cssText = 'gap:22px;height:100%;align-items:center';
  fill(wrap, [left, right]);
  fill(page, [wrap]);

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

  /** Pomodoro advances itself: work, short break, work, and a long break on the cycle. */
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
    playButton.replaceChildren(icon(running ? PATHS.pause : PATHS.play));
    playButton.title = running ? 'Pause' : 'Start';

    if (mode === 2) {
      readout.textContent = hmsms(elapsed());
      phaseLabel.textContent = 'Stopwatch';
      cycleLabel.textContent = running ? 'Running' : 'Stopped';
      fill(ringHost, [ring((elapsed() % 60000) / 60000, 132, 7)]);
      presetRow.hidden = true;
      return;
    }

    presetRow.hidden = false;
    const left = remaining();
    readout.textContent = mmss(left);
    if (mode === 1) {
      phaseLabel.textContent =
        phase === 'work' ? 'Work' : phase === 'long' ? 'Long break' : 'Break';
      cycleLabel.textContent = `${completed} completed`;
    } else {
      phaseLabel.textContent = 'Timer';
      cycleLabel.textContent = running ? 'Counting down' : 'Ready';
    }
    const colour = phase === 'work' || mode === 0 ? 'var(--accent)' : 'var(--good)';
    fill(ringHost, [ring(target ? 1 - left / target : 0, 132, 7, colour)]);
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
  return { tick, draw, isRunning: () => running, label: () => (mode === 2 ? hmsms(elapsed()) : mmss(remaining())) };
}
