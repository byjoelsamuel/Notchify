'use strict';

const https = require('https');

/**
 * The two network-backed widgets: weather and prayer times.
 *
 * Both use services that need no account and no API key, because a private local tool
 * should not require the user to go and register somewhere before a panel will fill in.
 * Nothing is sent but coordinates or a city name, and only when the widget is enabled.
 */

const TIMEOUT_MS = 8000;
const MAX_BYTES = 512 * 1024;

function getJson(url) {
  return new Promise((resolve, reject) => {
    const request = https.get(url, { timeout: TIMEOUT_MS }, (response) => {
      if (response.statusCode < 200 || response.statusCode >= 300) {
        response.resume();
        reject(new Error(`HTTP ${response.statusCode}`));
        return;
      }
      let body = '';
      response.setEncoding('utf8');
      response.on('data', (chunk) => {
        body += chunk;
        // A response this size is a sign something is wrong at the other end, and an
        // unbounded accumulator is how a widget turns into a memory leak.
        if (body.length > MAX_BYTES) {
          request.destroy();
          reject(new Error('response too large'));
        }
      });
      response.on('end', () => {
        try {
          resolve(JSON.parse(body));
        } catch (error) {
          reject(error);
        }
      });
    });
    request.on('timeout', () => request.destroy(new Error('timed out')));
    request.on('error', reject);
  });
}

/** WMO weather codes, collapsed to the handful of states worth drawing. */
const WEATHER_CODES = new Map([
  [0, 'clear'], [1, 'clear'], [2, 'cloudy'], [3, 'overcast'],
  [45, 'fog'], [48, 'fog'],
  [51, 'drizzle'], [53, 'drizzle'], [55, 'drizzle'], [56, 'drizzle'], [57, 'drizzle'],
  [61, 'rain'], [63, 'rain'], [65, 'rain'], [66, 'rain'], [67, 'rain'],
  [80, 'rain'], [81, 'rain'], [82, 'rain'],
  [71, 'snow'], [73, 'snow'], [75, 'snow'], [77, 'snow'], [85, 'snow'], [86, 'snow'],
  [95, 'storm'], [96, 'storm'], [99, 'storm'],
]);

function describe(code) {
  return WEATHER_CODES.get(code) || 'cloudy';
}

async function geocode(place) {
  const url =
    'https://geocoding-api.open-meteo.com/v1/search?count=1&language=en&format=json&name=' +
    encodeURIComponent(place);
  const data = await getJson(url);
  const hit = data && data.results && data.results[0];
  if (!hit) throw new Error('no such place');
  return { lat: hit.latitude, lon: hit.longitude, name: hit.name, country: hit.country };
}

async function weather(lat, lon) {
  const url =
    `https://api.open-meteo.com/v1/forecast?latitude=${lat}&longitude=${lon}` +
    '&current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m' +
    '&daily=temperature_2m_max,temperature_2m_min,weather_code&forecast_days=4&timezone=auto';
  const data = await getJson(url);
  const now = data.current || {};
  const daily = data.daily || {};
  return {
    temperature: Math.round(now.temperature_2m),
    feelsLike: Math.round(now.apparent_temperature),
    humidity: now.relative_humidity_2m,
    wind: Math.round(now.wind_speed_10m),
    isDay: now.is_day === 1,
    condition: describe(now.weather_code),
    days: (daily.time || []).slice(0, 4).map((date, i) => ({
      date,
      high: Math.round(daily.temperature_2m_max[i]),
      low: Math.round(daily.temperature_2m_min[i]),
      condition: describe(daily.weather_code[i]),
    })),
    fetched: Date.now(),
  };
}

async function prayer(city, country, method) {
  const url =
    'https://api.aladhan.com/v1/timingsByCity?city=' +
    encodeURIComponent(city) +
    '&country=' +
    encodeURIComponent(country) +
    `&method=${Number(method) || 2}`;
  const data = await getJson(url);
  const timings = (data && data.data && data.data.timings) || {};
  const wanted = ['Fajr', 'Dhuhr', 'Asr', 'Maghrib', 'Isha'];
  return {
    times: wanted.map((name) => ({ name, time: (timings[name] || '').slice(0, 5) })),
    date: (data.data && data.data.date && data.data.date.readable) || '',
    fetched: Date.now(),
  };
}

module.exports = { geocode, weather, prayer, getJson, describe };
