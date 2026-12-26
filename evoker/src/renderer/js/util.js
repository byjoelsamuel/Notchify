/* Formatting and the two bits of astronomy the interface leans on. */

export const el = (id) => document.getElementById(id);

export function html(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** Everything the user sees goes through here, so no widget can inject markup. */
export function fill(node, children) {
  node.replaceChildren(...children);
  return node;
}

export function pad(n) {
  return String(n).padStart(2, '0');
}

export function clockText(date, use24h, withSeconds) {
  let hours = date.getHours();
  let suffix = '';
  if (!use24h) {
    suffix = hours >= 12 ? ' PM' : ' AM';
    hours = hours % 12 || 12;
  }
  const base = `${use24h ? pad(hours) : hours}:${pad(date.getMinutes())}`;
  return withSeconds ? `${base}:${pad(date.getSeconds())}${suffix}` : `${base}${suffix}`;
}

const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const MONTHS = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];

export function dayText(date) {
  return `${DAYS[date.getDay()]}, ${date.getDate()} ${MONTHS[date.getMonth()]}`;
}

export function shortDay(date) {
  return DAYS[date.getDay()].slice(0, 3);
}

export function mmss(ms) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  if (minutes >= 60) {
    return `${Math.floor(minutes / 60)}:${pad(minutes % 60)}:${pad(seconds)}`;
  }
  return `${minutes}:${pad(seconds)}`;
}

export function hmsms(ms) {
  const total = Math.max(0, Math.floor(ms / 10));
  const hundredths = total % 100;
  const seconds = Math.floor(total / 100) % 60;
  const minutes = Math.floor(total / 6000);
  return `${pad(minutes)}:${pad(seconds)}.${pad(hundredths)}`;
}

export function bytes(size) {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${Math.round(size / 1024)} KB`;
  if (size < 1024 * 1024 * 1024) return `${(size / 1048576).toFixed(1)} MB`;
  return `${(size / 1073741824).toFixed(2)} GB`;
}

export function todayKey(date = new Date()) {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/* ---------------------------------------------------------------------------
   The moon
   ---------------------------------------------------------------------------
   Persona 3 runs on a lunar calendar, so the real phase is worth showing. This is
   the mean synodic approximation: it drifts by a few hours against the true phase,
   which no one can tell from a glyph a few pixels wide.
*/

const SYNODIC_DAYS = 29.530588853;
/* A known new moon: 2000-01-06 18:14 UTC. */
const NEW_MOON_EPOCH = Date.UTC(2000, 0, 6, 18, 14) / 86400000;

export function moonAge(date = new Date()) {
  const days = date.getTime() / 86400000;
  const age = (days - NEW_MOON_EPOCH) % SYNODIC_DAYS;
  return age < 0 ? age + SYNODIC_DAYS : age;
}

const PHASES = [
  { glyph: '\u25CF', name: 'New moon' },
  { glyph: '\u25D6', name: 'Waxing crescent' },
  { glyph: '\u25D1', name: 'First quarter' },
  { glyph: '\u25D6', name: 'Waxing gibbous' },
  { glyph: '\u25CB', name: 'Full moon' },
  { glyph: '\u25D7', name: 'Waning gibbous' },
  { glyph: '\u25D0', name: 'Last quarter' },
  { glyph: '\u25D7', name: 'Waning crescent' },
];

export function moonPhase(date = new Date()) {
  const age = moonAge(date);
  const index = Math.floor((age / SYNODIC_DAYS) * 8 + 0.5) % 8;
  const phase = PHASES[index];
  const fullIn = (SYNODIC_DAYS / 2 - age + SYNODIC_DAYS) % SYNODIC_DAYS;
  return { ...phase, age, index, fullIn: Math.round(fullIn) };
}

/**
 * The Dark Hour: midnight to one.
 *
 * Persona 3's conceit is a twenty-fifth hour hidden between one day and the next, and
 * an app with a clock in it has somewhere obvious to put that. During it the whole
 * palette turns green over black. It is the one piece of theming that changes by
 * itself, which is what makes it feel like the app knows what time it is.
 */
export function isDarkHour(date = new Date()) {
  return date.getHours() === 0;
}

/**
 * The part of the day, named the way Persona 3 names it.
 *
 * A clock already says the time, so the band underneath says what kind of time it is.
 * The Dark Hour is the one that matters: it is the only label the app gives that the
 * system clock cannot, and it is what the palette switch is announcing.
 */
export function partOfDay(date = new Date()) {
  const hour = date.getHours();
  if (hour === 0) return 'Dark Hour';
  if (hour < 6) return 'Late night';
  if (hour < 9) return 'Early morning';
  if (hour < 12) return 'Morning';
  if (hour < 14) return 'Lunchtime';
  if (hour < 17) return 'Afternoon';
  if (hour < 19) return 'After school';
  if (hour < 23) return 'Evening';
  return 'Late night';
}

/** A ring drawn as SVG. Used for water, the timer and the seek position. */
export function ring(fraction, size, width, color) {
  const radius = (size - width) / 2;
  const circumference = 2 * Math.PI * radius;
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('width', size);
  svg.setAttribute('height', size);
  svg.setAttribute('viewBox', `0 0 ${size} ${size}`);

  const track = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
  track.setAttribute('cx', size / 2);
  track.setAttribute('cy', size / 2);
  track.setAttribute('r', radius);
  track.setAttribute('fill', 'none');
  track.setAttribute('stroke', 'rgba(147,164,204,0.18)');
  track.setAttribute('stroke-width', width);

  const arc = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
  arc.setAttribute('cx', size / 2);
  arc.setAttribute('cy', size / 2);
  arc.setAttribute('r', radius);
  arc.setAttribute('fill', 'none');
  arc.setAttribute('stroke', color || 'var(--accent)');
  arc.setAttribute('stroke-width', width);
  arc.setAttribute('stroke-linecap', 'butt');
  arc.setAttribute('stroke-dasharray', circumference);
  arc.setAttribute('stroke-dashoffset', circumference * (1 - Math.min(1, Math.max(0, fraction))));
  arc.setAttribute('transform', `rotate(-90 ${size / 2} ${size / 2})`);
  arc.style.transition = 'stroke-dashoffset 0.4s var(--ease-in-out)';

  svg.append(track, arc);
  return svg;
}

export function icon(path, size = 17) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', size);
  svg.setAttribute('height', size);
  const node = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  node.setAttribute('d', path);
  node.setAttribute('fill', 'currentColor');
  svg.append(node);
  return svg;
}

export const PATHS = {
  play: 'M8 5v14l11-7L8 5z',
  pause: 'M6 5h4v14H6V5zm8 0h4v14h-4V5z',
  next: 'M6 18l8.5-6L6 6v12zM16 6h2v12h-2V6z',
  prev: 'M18 6l-8.5 6L18 18V6zM8 6H6v12h2V6z',
  plus: 'M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z',
  trash: 'M6 19a2 2 0 002 2h8a2 2 0 002-2V7H6v12zM19 4h-3.5l-1-1h-5l-1 1H5v2h14V4z',
  copy: 'M16 1H4a2 2 0 00-2 2v14h2V3h12V1zm3 4H8a2 2 0 00-2 2v14a2 2 0 002 2h11a2 2 0 002-2V7a2 2 0 00-2-2z',
  check: 'M9 16.2L4.8 12l-1.4 1.4L9 19 21 7l-1.4-1.4L9 16.2z',
  folder: 'M10 4H4a2 2 0 00-2 2v12a2 2 0 002 2h16a2 2 0 002-2V8a2 2 0 00-2-2h-8l-2-2z',
  reset: 'M12 5V1L7 6l5 5V7a6 6 0 11-6 6H4a8 8 0 108-8z',
  send: 'M2 21l21-9L2 3v7l15 2-15 2v7z',
  // Filled subpaths throughout: icon() paints with fill, never stroke.
  sun: 'M12 8a4 4 0 100 8 4 4 0 000-8zM11 1h2v3h-2zm0 19h2v3h-2zM1 11h3v2H1zm19 0h3v2h-3zM4.2 5.6l1.4-1.4 2.1 2.1-1.4 1.4zm12.1 12.1l1.4-1.4 2.1 2.1-1.4 1.4zM17.7 4.2l1.4 1.4-2.1 2.1-1.4-1.4zM5.6 19.8l-1.4-1.4 2.1-2.1 1.4 1.4z',
  speaker: 'M4 9v6h4l5 5V4L8 9H4zm13.5 3a4.5 4.5 0 00-2.5-4v8a4.5 4.5 0 002.5-4z',
  wifi: 'M12 20l3-3a4.2 4.2 0 00-6 0l3 3zm0-14a14 14 0 00-9.9 4.1l1.8 1.8a11.4 11.4 0 0116.2 0l1.8-1.8A14 14 0 0012 6zm0 5a8.5 8.5 0 00-6 2.5l1.8 1.8a6 6 0 018.4 0l1.8-1.8A8.5 8.5 0 0012 11z',
  moonIcon: 'M12 3a9 9 0 109 9 7 7 0 01-9-9z',
  grid: 'M3 3h8v8H3V3zm10 0h8v8h-8V3zM3 13h8v8H3v-8zm10 0h8v8h-8v-8z',
  bolt: 'M13 2L4 14h6l-1 8 9-12h-6l1-8z',
  note: 'M12 3v10.6A4 4 0 1014 17V7h4V3h-6z',
};
