import { el, html, fill, icon, PATHS } from '../util.js';

/**
 * Control centre: the switches Windows buries two menus deep.
 *
 * Volume and brightness are set here directly. The radios are not: toggling Wi-Fi or
 * Bluetooth from a user process is not something Windows allows without a driver-level
 * API, so those open the page that does own them rather than pretending to flip. A
 * button that looks like a toggle and is not one is worse than a shortcut that says so.
 */

export function mount(ctx) {
  const page = el('page-control');
  let brightness = 70;

  function slider(label, value, onInput, suffix = '%') {
    const card = html('div', 'card');
    const head = html('div', 'row');
    head.style.justifyContent = 'space-between';
    const name = html('div', 'label', label);
    const readout = html('div', 'mono', `${value}${suffix}`);
    readout.style.cssText = 'font-size:12px;font-weight:700';
    fill(head, [name, readout]);

    const input = html('input');
    input.type = 'range';
    input.min = '0';
    input.max = '100';
    input.value = String(value);
    input.style.cssText = 'width:100%;margin-top:10px';
    input.addEventListener('input', () => {
      readout.textContent = `${input.value}${suffix}`;
      onInput(Number(input.value));
    });

    fill(card, [head, input]);
    return { card, input, readout };
  }

  const brightnessControl = slider('Brightness', brightness, (value) => {
    brightness = value;
    ctx.api.brightness(value);
  });

  // Volume has no readable level without a COM call, so it is offered as nudges
  // rather than as a slider whose handle would start in the wrong place.
  const volumeCard = html('div', 'card');
  const volumeHead = html('div', 'label', 'Volume');
  const volumeRow = html('div', 'row');
  volumeRow.style.cssText = 'gap:6px;margin-top:9px';
  for (const [text, delta] of [['\u2212 5', -5], ['\u2212 1', -1], ['+ 1', 1], ['+ 5', 5]]) {
    const button = html('button', 'btn');
    button.append(html('span', null, text));
    button.addEventListener('click', () => ctx.api.volume(delta));
    volumeRow.append(button);
  }
  fill(volumeCard, [volumeHead, volumeRow]);

  const SHORTCUTS = [
    ['Wi-Fi', 'wifi'],
    ['Bluetooth', 'bluetooth'],
    ['Aeroplane mode', 'airplane'],
    ['Settings', 'settings'],
    ['Lock', 'lock'],
    ['Sleep', 'sleep'],
  ];

  const shortcutCard = html('div', 'card');
  const shortcutHead = html('div', 'label', 'Shortcuts');
  const shortcutGrid = html('div', 'grid-3');
  shortcutGrid.style.marginTop = '9px';
  for (const [label, action] of SHORTCUTS) {
    const button = html('button', 'btn');
    button.append(html('span', null, label));
    button.style.textAlign = 'center';
    button.addEventListener('click', () => ctx.api.power(action));
    shortcutGrid.append(button);
  }
  fill(shortcutCard, [shortcutHead, shortcutGrid]);

  const note = html('div', 'faint');
  note.style.cssText = 'font-size:10px;margin-top:10px;line-height:1.5';
  note.textContent =
    'Wi-Fi, Bluetooth and aeroplane mode open their Windows settings page. Windows does not let an ordinary program switch the radios itself.';

  const grid = html('div', 'grid-2');
  grid.style.gap = '12px';
  fill(grid, [brightnessControl.card, volumeCard]);

  fill(page, [grid, html('div'), shortcutCard, note]);
  page.children[1].style.height = '12px';

  return {
    draw() {},
    setBrightness(value) {
      if (typeof value !== 'number' || value === brightness) return;
      brightness = value;
      brightnessControl.input.value = String(value);
      brightnessControl.readout.textContent = `${value}%`;
    },
  };
}
