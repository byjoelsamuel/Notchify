const SVG = 'http://www.w3.org/2000/svg';

/**
 * A cassette whose spools wind as the track plays.
 *
 * The detail that makes it read as a cassette rather than two circles is the tape
 * moving across: the left spool starts full and shrinks, the right starts bare and
 * fills, and the slack between them follows. Radius goes as the square root of the
 * wound fraction, because tape thickness is constant, so the area of the annulus is
 * what grows linearly, not the radius. A linear radius looks wrong at both ends.
 */

const HUB = 13;
const FULL = 34;

function node(name, attrs) {
  const element = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attrs)) element.setAttribute(key, value);
  return element;
}

function spoolRadius(fraction) {
  const area = Math.max(0, Math.min(1, fraction));
  return Math.sqrt(HUB * HUB + area * (FULL * FULL - HUB * HUB));
}

export function createCassette() {
  const width = 300;
  const height = 192;
  const svg = node('svg', { viewBox: `0 0 ${width} ${height}`, width, height });

  const body = node('rect', {
    x: 4, y: 4, width: width - 8, height: height - 8, rx: 10,
    fill: 'var(--ink)', stroke: 'rgba(91,140,255,.28)', 'stroke-width': 1,
  });

  const sheen = node('rect', {
    x: 4, y: 4, width: width - 8, height: (height - 8) / 2, rx: 10,
    fill: 'rgba(255,255,255,.035)',
  });

  // The paper label, where the title goes.
  const label = node('rect', {
    x: 22, y: 20, width: width - 44, height: 44, rx: 3,
    fill: 'rgba(47,107,255,.14)', stroke: 'rgba(91,140,255,.3)', 'stroke-width': 1,
  });
  const labelLine = node('line', {
    x1: 30, y1: 52, x2: width - 30, y2: 52,
    stroke: 'rgba(147,164,204,.22)', 'stroke-width': 1,
  });
  const title = node('text', {
    x: width / 2, y: 42, 'text-anchor': 'middle',
    fill: 'var(--ice)', 'font-size': 13, 'font-weight': 700,
  });

  // The transparent window the spools show through.
  const windowPane = node('rect', {
    x: 46, y: 78, width: width - 92, height: 84, rx: 6,
    fill: 'rgba(0,0,0,.42)', stroke: 'rgba(147,164,204,.18)', 'stroke-width': 1,
  });

  const cy = 120;
  const leftX = 96;
  const rightX = width - 96;

  const tape = node('path', { fill: 'none', stroke: 'rgba(120,140,190,.55)', 'stroke-width': 5 });

  const spools = [leftX, rightX].map((cx) => {
    const group = node('g', {});
    const wound = node('circle', { cx, cy, r: HUB, fill: '#2a3150', stroke: 'rgba(120,140,190,.5)', 'stroke-width': 1 });
    const hub = node('circle', { cx, cy, r: HUB, fill: 'var(--void)', stroke: 'var(--accent)', 'stroke-width': 2 });
    // Teeth, so rotation is visible: a plain circle turning looks like nothing at all.
    const teeth = node('g', {});
    for (let i = 0; i < 6; i++) {
      const angle = (i / 6) * Math.PI * 2;
      teeth.append(node('line', {
        x1: cx + Math.cos(angle) * 4, y1: cy + Math.sin(angle) * 4,
        x2: cx + Math.cos(angle) * (HUB - 2), y2: cy + Math.sin(angle) * (HUB - 2),
        stroke: 'var(--accent)', 'stroke-width': 2, 'stroke-linecap': 'round',
      }));
    }
    teeth.style.transformOrigin = `${cx}px ${cy}px`;
    teeth.style.animation = 'spin 2.2s linear infinite';
    group.append(wound, hub, teeth);
    return { group, wound, teeth };
  });

  svg.append(body, sheen, label, labelLine, title, windowPane, tape, spools[0].group, spools[1].group);

  return {
    svg,
    update({ progress, playing, trackTitle }) {
      const done = Math.max(0, Math.min(1, progress || 0));
      const leftR = spoolRadius(1 - done);
      const rightR = spoolRadius(done);

      spools[0].wound.setAttribute('r', leftR.toFixed(2));
      spools[1].wound.setAttribute('r', rightR.toFixed(2));

      // The tape runs from the top of one spool, down past the head, and up to the
      // other, so the slack follows the spools as they change size.
      tape.setAttribute(
        'd',
        `M ${leftX} ${cy - leftR} L ${leftX} ${cy - leftR - 4} ` +
          `Q ${width / 2} ${cy - 6} ${rightX} ${cy - rightR - 4} ` +
          `L ${rightX} ${cy - rightR}`
      );

      for (const spool of spools) {
        spool.teeth.style.animationPlayState = playing ? 'running' : 'paused';
      }

      // SVG text has no ellipsis, so the title is cut to what the label holds.
      const text = trackTitle || '';
      title.textContent = text.length > 26 ? `${text.slice(0, 25)}\u2026` : text;
      svg.style.opacity = trackTitle ? '1' : '0.4';
    },
  };
}
