'use strict';

const https = require('https');

/**
 * Ask: a question from the notch, answered by whichever provider the user has a key
 * for.
 *
 * The key is the user's own. It is stored in their settings file, sent to the provider
 * they chose and to nobody else, and there is no account and no server of ours in the
 * path. A provider the user has not configured is simply unavailable.
 */

const PROVIDERS = {
  anthropic: {
    host: 'api.anthropic.com',
    path: '/v1/messages',
    defaultModel: 'claude-sonnet-5-5',
    headers: (key) => ({
      'x-api-key': key,
      'anthropic-version': '2023-06-01',
      'content-type': 'application/json',
    }),
    body: (model, prompt) =>
      JSON.stringify({
        model,
        max_tokens: 700,
        messages: [{ role: 'user', content: prompt }],
      }),
    extract: (json) =>
      (json.content || []).map((part) => part.text || '').join('').trim(),
  },
  openai: {
    host: 'api.openai.com',
    path: '/v1/chat/completions',
    defaultModel: 'gpt-4o-mini',
    headers: (key) => ({ authorization: `Bearer ${key}`, 'content-type': 'application/json' }),
    body: (model, prompt) =>
      JSON.stringify({ model, max_tokens: 700, messages: [{ role: 'user', content: prompt }] }),
    extract: (json) => ((json.choices || [])[0]?.message?.content || '').trim(),
  },
  openrouter: {
    host: 'openrouter.ai',
    path: '/api/v1/chat/completions',
    defaultModel: 'anthropic/claude-sonnet-4.5',
    headers: (key) => ({ authorization: `Bearer ${key}`, 'content-type': 'application/json' }),
    body: (model, prompt) =>
      JSON.stringify({ model, max_tokens: 700, messages: [{ role: 'user', content: prompt }] }),
    extract: (json) => ((json.choices || [])[0]?.message?.content || '').trim(),
  },
  gemini: {
    host: 'generativelanguage.googleapis.com',
    path: '/v1beta/models/{model}:generateContent',
    defaultModel: 'gemini-2.0-flash',
    headers: (key) => ({ 'x-goog-api-key': key, 'content-type': 'application/json' }),
    body: (model, prompt) => JSON.stringify({ contents: [{ parts: [{ text: prompt }] }] }),
    extract: (json) =>
      ((json.candidates || [])[0]?.content?.parts || []).map((p) => p.text || '').join('').trim(),
  },
};

const TIMEOUT_MS = 45000;

function ask({ provider, model, key, prompt }) {
  return new Promise((resolve, reject) => {
    const spec = PROVIDERS[provider];
    if (!spec) return reject(new Error('unknown provider'));
    if (!key) return reject(new Error('no API key set'));

    const chosen = model || spec.defaultModel;
    const payload = spec.body(chosen, prompt);
    const options = {
      host: spec.host,
      path: spec.path.replace('{model}', encodeURIComponent(chosen)),
      method: 'POST',
      headers: { ...spec.headers(key), 'content-length': Buffer.byteLength(payload) },
      timeout: TIMEOUT_MS,
    };

    const request = https.request(options, (response) => {
      let body = '';
      response.setEncoding('utf8');
      response.on('data', (chunk) => (body += chunk));
      response.on('end', () => {
        try {
          const json = JSON.parse(body);
          if (response.statusCode < 200 || response.statusCode >= 300) {
            // Surface the provider's own wording: "insufficient quota" and "bad key"
            // need different fixes and only they know which it was.
            const message =
              json.error?.message || json.message || `HTTP ${response.statusCode}`;
            reject(new Error(message));
            return;
          }
          const text = spec.extract(json);
          resolve(text || '(empty answer)');
        } catch {
          reject(new Error('could not read the answer'));
        }
      });
    });

    request.on('timeout', () => request.destroy(new Error('timed out')));
    request.on('error', reject);
    request.write(payload);
    request.end();
  });
}

module.exports = { ask, PROVIDERS: Object.keys(PROVIDERS) };
