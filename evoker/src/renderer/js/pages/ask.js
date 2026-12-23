import { el, html, fill, icon, PATHS } from '../util.js';

/**
 * Ask: a question from the notch.
 *
 * The key is the user's own and lives in their settings file. Nothing is sent anywhere
 * until they press send, and then only to the provider they picked. If no key is set
 * the page says so and points at settings rather than failing on submit.
 */

export function mount(ctx) {
  const page = el('page-ask');
  let busy = false;

  const input = html('textarea');
  input.rows = 2;
  input.placeholder = 'Ask something, then Ctrl and Enter';
  input.style.cssText = 'resize:none;font-size:12.5px;line-height:1.5';
  input.addEventListener('focus', () => ctx.textFocus(true));
  input.addEventListener('blur', () => ctx.textFocus(false));
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) submit();
  });

  const sendButton = html('button', 'btn');
  sendButton.append(html('span', null, 'Send'));
  sendButton.addEventListener('click', submit);

  const providerLabel = html('div', 'faint');
  providerLabel.style.cssText = 'font-size:10px;letter-spacing:.08em;text-transform:uppercase';

  const row = html('div', 'row');
  row.style.cssText = 'gap:9px;margin-top:9px;align-items:center';
  fill(row, [sendButton, providerLabel]);

  const answer = html('div', 'card scroll');
  answer.style.cssText =
    'margin-top:12px;height:214px;font-size:12.5px;line-height:1.6;white-space:pre-wrap;' +
    '-webkit-user-select:text;user-select:text;overflow-y:auto';

  fill(page, [input, row, answer]);

  function setAnswer(text, tone) {
    answer.textContent = text;
    answer.style.borderLeftColor =
      tone === 'bad' ? 'var(--warn)' : tone === 'wait' ? 'var(--ice-faint)' : 'var(--accent)';
  }

  setAnswer('Answers appear here.', 'wait');

  async function submit() {
    if (busy) return;
    const prompt = input.value.trim();
    if (!prompt) return;
    const settings = ctx.settings();
    if (!settings.askKey) {
      setAnswer('No API key set. Add one under settings, then try again.', 'bad');
      return;
    }

    busy = true;
    sendButton.classList.add('on');
    setAnswer('Thinking.', 'wait');

    const result = await ctx.api.ask(prompt);
    busy = false;
    sendButton.classList.remove('on');

    if (result.error) {
      setAnswer(result.error, 'bad');
      return;
    }
    setAnswer(result.text, 'good');
  }

  function draw() {
    const settings = ctx.settings();
    providerLabel.textContent = settings.askKey
      ? `${settings.askProvider}${settings.askModel ? ` · ${settings.askModel}` : ''}`
      : 'no key set';
  }

  draw();
  return { draw };
}
