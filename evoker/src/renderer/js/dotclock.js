/**
 * A dot-matrix clock.
 *
 * Seven rows of five, the shape a segment display would have if it were made of
 * lamps, drawn as a grid of circles so unlit dots stay faintly visible. That residual
 * grid is the whole character of the thing: without it the digits float and it reads
 * as an ordinary font rather than a panel of bulbs.
 */

const GLYPHS = {
  0: ['01110', '10001', '10011', '10101', '11001', '10001', '01110'],
  1: ['00100', '01100', '00100', '00100', '00100', '00100', '01110'],
  2: ['01110', '10001', '00001', '00010', '00100', '01000', '11111'],
  3: ['11111', '00010', '00100', '00010', '00001', '10001', '01110'],
  4: ['00010', '00110', '01010', '10010', '11111', '00010', '00010'],
  5: ['11111', '10000', '11110', '00001', '00001', '10001', '01110'],
  6: ['00110', '01000', '10000', '11110', '10001', '10001', '01110'],
  7: ['11111', '00001', '00010', '00100', '01000', '01000', '01000'],
  8: ['01110', '10001', '10001', '01110', '10001', '10001', '01110'],
  9: ['01110', '10001', '10001', '01111', '00001', '00010', '01100'],
  ':': ['000', '000', '010', '000', '000', '010', '000'],
  ' ': ['000', '000', '000', '000', '000', '000', '000'],
};

const SVGNS = 'http://www.w3.org/2000/svg';
const ROWS = 7;
const PITCH = 4.4;
const RADIUS = 1.5;

export function createDotClock(text = '00:00') {
  const svg = document.createElementNS(SVGNS, 'svg');
  let dots = [];
  let current = '';

  function build(value) {
    const columns = [...value].reduce((total, ch) => total + (GLYPHS[ch] || GLYPHS[' '])[0].length + 1, 0) - 1;
    const width = columns * PITCH;
    const height = ROWS * PITCH;
    svg.setAttribute('viewBox', `0 0 ${width} ${height}`);
    svg.setAttribute('width', width);
    svg.setAttribute('height', height);

    const made = [];
    let x = 0;
    for (const ch of value) {
      const glyph = GLYPHS[ch] || GLYPHS[' '];
      for (let row = 0; row < ROWS; row++) {
        for (let col = 0; col < glyph[row].length; col++) {
          const dot = document.createElementNS(SVGNS, 'circle');
          dot.setAttribute('cx', (x + col) * PITCH + PITCH / 2);
          dot.setAttribute('cy', row * PITCH + PITCH / 2);
          dot.setAttribute('r', RADIUS);
          made.push({ node: dot, lit: glyph[row][col] === '1' });
        }
      }
      x += glyph[0].length + 1;
    }

    svg.replaceChildren(...made.map((d) => d.node));
    dots = made;
    paint();
  }

  function paint() {
    for (const dot of dots) {
      dot.node.setAttribute('fill', dot.lit ? 'var(--accent)' : 'rgba(255,255,255,.07)');
    }
  }

  function update(value) {
    if (value === current) return;
    // The layout only has to be rebuilt when the shape changes, which for a clock is
    // the jump between one and two digits of hour, not every minute.
    if (value.length !== current.length) {
      current = value;
      build(value);
      return;
    }
    current = value;
    let index = 0;
    for (const ch of value) {
      const glyph = GLYPHS[ch] || GLYPHS[' '];
      for (let row = 0; row < ROWS; row++) {
        for (let col = 0; col < glyph[row].length; col++) {
          dots[index].lit = glyph[row][col] === '1';
          index += 1;
        }
      }
    }
    paint();
  }

  build(text);
  return { svg, update };
}
