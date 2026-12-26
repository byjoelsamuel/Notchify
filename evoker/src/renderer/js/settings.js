import { el, html, fill } from './util.js';

/**
 * Settings, as a page in the rail rather than a separate window.
 *
 * Every control writes through immediately: there is no Save button, because a panel
 * that closes on mouse-out is the wrong place to ask someone to confirm anything.
 */

const ACCENTS = [
  ['#2f6bff', 'Electric blue'],
  ['#6fe3b4', 'Dark hour green'],
  ['#c2203a', 'Blood red'],
  ['#b278ff', 'Violet'],
  ['#ffb02e', 'Amber'],
  ['#ff4f9a', 'Magenta'],
];

export function mountSettings(ctx, hooks) {
  // Added to the rail at runtime so the markup does not have to carry a tab that is
  // only ever reached through the gear.
  const section = html('section', 'page');
  section.id = 'page-settings';
  section.dataset.title = 'Settings';
  el('content').append(section);

  function field(label, control, hint) {
    const card = html('div', 'card');
    card.style.marginBottom = '9px';
    const children = [html('div', 'label', label), control];
    if (hint) {
      const note = html('div', 'faint', hint);
      note.style.cssText = 'font-size:9.5px;margin-top:5px;line-height:1.5';
      children.push(note);
    }
    control.style.marginTop = '7px';
    return fill(card, children);
  }

  function toggle(label, key, hint) {
    const button = html('button', 'btn');
    button.textContent = label;
    button.addEventListener('click', () => {
      ctx.save({ [key]: !ctx.settings()[key] }).then(() => ctx.refresh());
    });
    button.dataset.key = key;
    if (hint) button.title = hint;
    return button;
  }

  const toggles = [
    toggle('24 hour clock', 'clock24h'),
    toggle('Seconds', 'showSeconds'),
    toggle('Menu bar', 'showMenubar'),
    toggle('Dock', 'showDock'),
    toggle('Quiet mode', 'quietMode'),
    toggle('Prayer times', 'showPrayer'),
    toggle('Wide home', 'wideHome'),
  ];
  const toggleRow = html('div', 'row');
  toggleRow.style.cssText = 'gap:5px;flex-wrap:wrap';
  fill(toggleRow, toggles);

  const accentRow = html('div', 'row');
  accentRow.style.cssText = 'gap:6px;flex-wrap:wrap';
  const swatches = ACCENTS.map(([colour, name]) => {
    const swatch = html('button');
    swatch.title = name;
    swatch.style.cssText = `width:30px;height:24px;border:1px solid rgba(255,255,255,.14);cursor:pointer;
      background:${colour};clip-path:polygon(5px 0,100% 0,calc(100% - 5px) 100%,0 100%)`;
    swatch.addEventListener('click', () => ctx.save({ accent: colour }).then(() => ctx.refresh()));
    swatch.dataset.colour = colour;
    return swatch;
  });
  fill(accentRow, swatches);

  const pomodoroRow = html('div', 'grid-3');
  const pomodoroInputs = {};
  for (const [key, label] of [
    ['pomodoroWork', 'Work'],
    ['pomodoroBreak', 'Break'],
    ['pomodoroLongBreak', 'Long'],
  ]) {
    const wrap = html('div');
    const input = html('input');
    input.type = 'number';
    input.min = '1';
    input.max = '180';
    input.addEventListener('change', () =>
      ctx.save({ [key]: Math.max(1, Math.min(180, Number(input.value) || 25)) })
    );
    pomodoroInputs[key] = input;
    fill(wrap, [html('div', 'faint', label), input]);
    wrap.firstChild.style.cssText = 'font-size:9px;letter-spacing:.1em;text-transform:uppercase;margin-bottom:4px';
    pomodoroRow.append(wrap);
  }

  const placeInput = html('input');
  placeInput.type = 'text';
  placeInput.placeholder = 'City, then Enter';
  placeInput.addEventListener('focus', () => ctx.textFocus(true));
  placeInput.addEventListener('blur', () => ctx.textFocus(false));
  placeInput.addEventListener('keydown', async (event) => {
    if (event.key !== 'Enter') return;
    const place = placeInput.value.trim();
    if (!place) return;
    placeInput.disabled = true;
    const result = await ctx.api.weather.search(place);
    placeInput.disabled = false;
    if (result.error) {
      placeInput.value = '';
      placeInput.placeholder = result.error;
      return;
    }
    placeInput.value = '';
    await ctx.refresh();
    hooks.refreshWeather();
  });

  const prayerCity = html('input');
  prayerCity.type = 'text';
  prayerCity.placeholder = 'City';
  prayerCity.addEventListener('focus', () => ctx.textFocus(true));
  prayerCity.addEventListener('blur', () => ctx.textFocus(false));
  prayerCity.addEventListener('change', () =>
    ctx.save({ prayerCity: prayerCity.value.trim() }).then(hooks.refreshPrayer)
  );

  const prayerCountry = html('input');
  prayerCountry.type = 'text';
  prayerCountry.placeholder = 'Country';
  prayerCountry.addEventListener('focus', () => ctx.textFocus(true));
  prayerCountry.addEventListener('blur', () => ctx.textFocus(false));
  prayerCountry.addEventListener('change', () =>
    ctx.save({ prayerCountry: prayerCountry.value.trim() }).then(hooks.refreshPrayer)
  );

  const prayerRow = html('div', 'grid-2');
  fill(prayerRow, [prayerCity, prayerCountry]);

  const providerSelect = html('select');
  for (const name of ['anthropic', 'openai', 'openrouter', 'gemini']) {
    const option = html('option', null, name);
    option.value = name;
    providerSelect.append(option);
  }
  providerSelect.addEventListener('change', () =>
    ctx.save({ askProvider: providerSelect.value }).then(() => ctx.refresh())
  );

  const keyInput = html('input');
  keyInput.type = 'password';
  keyInput.placeholder = 'API key';
  keyInput.addEventListener('focus', () => ctx.textFocus(true));
  keyInput.addEventListener('blur', () => ctx.textFocus(false));
  keyInput.addEventListener('change', () =>
    ctx.save({ askKey: keyInput.value.trim() }).then(() => ctx.refresh())
  );

  const modelInput = html('input');
  modelInput.type = 'text';
  modelInput.placeholder = 'Model (optional)';
  modelInput.addEventListener('focus', () => ctx.textFocus(true));
  modelInput.addEventListener('blur', () => ctx.textFocus(false));
  modelInput.addEventListener('change', () =>
    ctx.save({ askModel: modelInput.value.trim() }).then(() => ctx.refresh())
  );

  const askRow = html('div', 'grid-2');
  fill(askRow, [providerSelect, keyInput]);

  const quitButton = html('button', 'btn');
  quitButton.textContent = 'Quit Evoker';
  quitButton.style.borderColor = 'var(--warn)';
  quitButton.style.color = 'var(--warn)';
  quitButton.addEventListener('click', () => ctx.api.quit());

  const columns = html('div', 'grid-2');
  columns.style.cssText = 'gap:12px;height:100%';

  const leftColumn = html('div', 'scroll');
  leftColumn.style.cssText = 'height:238px;padding-right:5px';
  // Each widget is its own window, so toggling one creates or closes it rather than
  // just hiding a panel.
  const widgetRow = html('div', 'row');
  widgetRow.style.cssText = 'gap:5px;flex-wrap:wrap';
  const widgetButtons = [
    ['Clock', 'clock'],
    ['Weather', 'weather'],
    ['Greeting', 'greeting'],
    ['Calendar', 'calendar'],
    ['Tasks', 'tasks'],
  ].map(([label, kind]) => {
    const button = html('button', 'btn');
    button.textContent = label;
    button.dataset.kind = kind;
    button.addEventListener('click', () => {
      const on = ctx.settings().widgetsOn || [];
      const next = on.includes(kind) ? on.filter((k) => k !== kind) : [...on, kind];
      ctx.save({ widgetsOn: next }).then(() => ctx.refresh());
    });
    return button;
  });
  fill(widgetRow, widgetButtons);

  // Tahoe leaves the strip bare over the wallpaper; the older bars put a tinted
  // sheet behind it. Neither is more correct, so both are offered.
  const barRow = html('div', 'row');
  barRow.style.gap = '5px';
  const barButtons = [
    ['Tinted', 'classic'],
    ['Clear', 'tahoe'],
  ].map(([label, value]) => {
    const button = html('button', 'btn');
    button.textContent = label;
    button.dataset.bar = value;
    button.addEventListener('click', () => {
      ctx.save({ barStyle: value }).then(() => ctx.refresh());
    });
    return button;
  });
  fill(barRow, barButtons);

  const styleRow = html('div', 'row');
  styleRow.style.cssText = 'gap:5px';
  const styleButtons = [['Record', 'vinyl'], ['Cassette', 'cassette']].map(([label, value]) => {
    const button = html('button', 'btn');
    button.textContent = label;
    button.dataset.style = value;
    button.addEventListener('click', () => ctx.save({ mediaStyle: value }).then(() => ctx.refresh()));
    return button;
  });
  fill(styleRow, styleButtons);

  fill(leftColumn, [
    field('Display', toggleRow),
    field('Menu bar', barRow, 'A strip across the top edge, with the notch in the middle of it.'),
    field('Music art', styleRow),
    field('Desktop widgets', widgetRow, 'Drag a widget to move it. They sit on the wallpaper, so an open window covers them.'),
    field('Accent', accentRow),
    field('Pomodoro minutes', pomodoroRow),
  ]);

  const rightColumn = html('div', 'scroll');
  rightColumn.style.cssText = 'height:238px;padding-right:5px';
  fill(rightColumn, [
    field('Weather location', placeInput, 'Looked up through Open-Meteo. Only the place name is sent.'),
    field('Prayer times', prayerRow, 'Times come from the Aladhan API.'),
    field('Ask', askRow, 'Your own key, stored in your settings file and sent only to that provider.'),
    field('Model', modelInput),
    field('Danger', quitButton),
  ]);

  fill(columns, [leftColumn, rightColumn]);
  fill(section, [columns]);

  function draw() {
    const settings = ctx.settings();
    for (const button of toggles) {
      button.classList.toggle('on', !!settings[button.dataset.key]);
    }
    for (const button of barButtons) {
      button.classList.toggle('on', (settings.barStyle || 'classic') === button.dataset.bar);
    }
    const widgetsOn = settings.widgetsOn || [];
    for (const button of widgetButtons) {
      button.classList.toggle('on', widgetsOn.includes(button.dataset.kind));
    }
    for (const button of styleButtons) {
      button.classList.toggle('on', (settings.mediaStyle || 'vinyl') === button.dataset.style);
    }
    for (const swatch of swatches) {
      swatch.style.outline =
        swatch.dataset.colour === settings.accent ? '2px solid var(--ice)' : 'none';
    }
    for (const [key, input] of Object.entries(pomodoroInputs)) {
      if (document.activeElement !== input) input.value = String(settings[key] ?? '');
    }
    if (document.activeElement !== prayerCity) prayerCity.value = settings.prayerCity || '';
    if (document.activeElement !== prayerCountry) prayerCountry.value = settings.prayerCountry || '';
    if (document.activeElement !== providerSelect) providerSelect.value = settings.askProvider || 'anthropic';
    if (document.activeElement !== modelInput) modelInput.value = settings.askModel || '';
    // Never put the stored key back in the box: it would be readable from the panel.
    keyInput.placeholder = settings.askKey ? 'Key saved. Type to replace' : 'API key';
    if (settings.weatherPlace) placeInput.placeholder = settings.weatherPlace;
  }

  draw();
  return { draw };
}
