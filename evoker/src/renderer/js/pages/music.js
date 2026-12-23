import { el, html, fill, mmss, icon, PATHS } from '../util.js';
import { createCassette } from '../cassette.js';

/**
 * Music: the transport, the position, and a record that turns while it plays.
 *
 * Windows reports a position and the moment it was measured, not a live counter, so
 * the readout here extrapolates from that timestamp between updates. Without it the
 * seek bar advances in one-second jumps, which looks broken next to a spinning disc.
 */

export function mount(ctx) {
  const page = el('page-music');
  let media = null;
  let measuredAt = 0;

  const cassette = createCassette();
  const art = html('div');
  art.style.cssText = 'flex:none;cursor:pointer';
  art.title = 'Click to switch between the record and the cassette';

  const disc = html('div', 'disc');
  disc.style.cssText = `
    width:150px;height:150px;flex:none;border-radius:50%;position:relative;
    background:
      radial-gradient(circle at 50% 50%, var(--void) 0 16%, transparent 16.5%),
      repeating-radial-gradient(circle at 50% 50%, rgba(255,255,255,.05) 0 2px, transparent 2px 4px),
      conic-gradient(from 0deg, var(--blue-deep), var(--blue), var(--blue-deep), var(--ink), var(--blue-deep));
    box-shadow: 0 12px 34px rgba(0,0,0,.6), inset 0 0 0 1px rgba(91,140,255,.22);
    animation: spin 6s linear infinite;
  `;

  const title = html('div', 'display');
  title.style.cssText = 'font-size:22px;line-height:1.1;letter-spacing:-.02em';
  const artist = html('div', 'muted');
  artist.style.cssText = 'font-size:13px;margin-top:5px';
  const album = html('div', 'label');
  album.style.marginTop = '3px';

  const bar = html('div');
  bar.style.cssText =
    'height:5px;background:rgba(147,164,204,.18);position:relative;cursor:pointer;margin-top:16px;' +
    'clip-path:polygon(3px 0,100% 0,calc(100% - 3px) 100%,0 100%)';
  const barFill = html('div');
  barFill.style.cssText =
    'position:absolute;inset:0 auto 0 0;background:var(--accent);width:0%;transition:width .25s linear';
  bar.append(barFill);
  // Seeking is not exposed by the session API, only by each player, so the bar reads
  // rather than writes. Saying so in the tooltip beats a control that silently does
  // nothing.
  bar.title = 'Position';

  const times = html('div', 'row');
  times.style.cssText = 'justify-content:space-between;margin-top:6px';
  const atText = html('div', 'faint mono', '0:00');
  atText.style.fontSize = '10.5px';
  const ofText = html('div', 'faint mono', '0:00');
  ofText.style.fontSize = '10.5px';
  fill(times, [atText, ofText]);

  const prevButton = html('button', 'icon-btn');
  prevButton.append(icon(PATHS.prev, 20));
  prevButton.title = 'Previous';
  prevButton.addEventListener('click', () => ctx.api.media('previous'));

  const playButton = html('button', 'icon-btn');
  playButton.style.cssText = 'width:48px;height:48px;background:var(--accent);color:var(--void)';
  playButton.title = 'Play or pause';
  playButton.addEventListener('click', () => ctx.api.media('playpause'));

  const nextButton = html('button', 'icon-btn');
  nextButton.append(icon(PATHS.next, 20));
  nextButton.title = 'Next';
  nextButton.addEventListener('click', () => ctx.api.media('next'));

  const transport = html('div', 'row');
  transport.style.cssText = 'gap:12px;margin-top:16px;align-items:center';
  fill(transport, [prevButton, playButton, nextButton]);

  const info = html('div');
  info.style.cssText = 'flex:1;min-width:0';
  fill(info, [album, title, artist, bar, times, transport]);

  // Clicking the art switches style, which is where someone would try first; the
  // setting exists so the choice survives a restart.
  art.addEventListener('click', () => {
    const next = ctx.settings().mediaStyle === 'cassette' ? 'vinyl' : 'cassette';
    ctx.save({ mediaStyle: next }).then(() => ctx.refresh());
  });

  const wrap = html('div', 'row');
  wrap.style.cssText = 'gap:24px;height:100%;align-items:center';
  fill(wrap, [art, info]);
  fill(page, [wrap]);

  function position() {
    if (!media) return 0;
    const base = media.position || 0;
    if (!media.playing) return base;
    // The timestamp Windows gives is when the position was sampled; between samples
    // the true position is that plus however long ago the sample arrived.
    return Math.min(media.duration || 0, base + (Date.now() - measuredAt));
  }

  function drawArt() {
    const style = ctx.settings().mediaStyle === 'cassette' ? 'cassette' : 'vinyl';
    const total = media && media.duration ? media.duration : 0;
    const playing = !!(media && media.playing && media.title);

    if (style === 'cassette') {
      if (art.firstChild !== cassette.svg) fill(art, [cassette.svg]);
      cassette.update({
        progress: total ? position() / total : 0,
        playing,
        trackTitle: media && media.title ? media.title : '',
      });
      return;
    }

    if (art.firstChild !== disc) fill(art, [disc]);
    disc.style.animationPlayState = playing ? 'running' : 'paused';
    disc.style.opacity = media && media.title ? '1' : '0.35';
  }

  function draw() {
    drawArt();
    if (!media || !media.title) {
      title.textContent = 'Nothing playing';
      artist.textContent = 'Start something and it shows up here';
      album.textContent = '';
      barFill.style.width = '0%';
      atText.textContent = '0:00';
      ofText.textContent = '0:00';
      playButton.replaceChildren(icon(PATHS.play, 22));
      return;
    }

    title.textContent = media.title;
    artist.textContent = media.artist || '';
    album.textContent = media.album || '';
    playButton.replaceChildren(icon(media.playing ? PATHS.pause : PATHS.play, 22));

    const at = position();
    const total = media.duration || 0;
    barFill.style.width = total ? `${Math.min(100, (at / total) * 100)}%` : '0%';
    atText.textContent = mmss(at);
    ofText.textContent = mmss(total);
  }

  draw();
  return {
    draw,
    setMedia(next) {
      // A fresh sample resets the extrapolation baseline; an identical one does not,
      // or the bar would stall for a second after every poll.
      const changed = !media || !next || media.title !== next.title || next.position !== media.position;
      media = next;
      if (changed) measuredAt = Date.now();
      draw();
    },
  };
}
