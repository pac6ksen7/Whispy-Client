/** Chmurka z ASCII: znaki gęstsze tam, gdzie chmura jest jaśniejsza. */

export const COLUMNS = 50;
export const ROWS = 16;

/** Mała wersja na pasek tytułu. Z niej powstaje też ikona programu (`dev/ikona.py`). */
export const LOGO = ['   .--.    ', '.-(    )   ', '(       ). ', '(_________)'];

/** Znaki od najciemniejszego do najjaśniejszego. */
const RAMP = ' .:-=+*#%@';

/** Znak ma proporcje 2:3, więc wysokość liczymy w szerokościach znaku. */
const ASPECT = 1.5;

/** Kłęby chmury: środek i promień w szerokościach znaku. */
const PUFFS = [
  { x: 8.5, y: 18.5, r: 5.6 },
  { x: 16, y: 13.1, r: 7.6 },
  { x: 27, y: 12.1, r: 8.2 },
  { x: 36.5, y: 14.9, r: 6.8 },
  { x: 42.5, y: 19.1, r: 5 },
  { x: 25, y: 18.5, r: 8 },
];
/** Chmura ma płaski spód. */
const BASE = 23.4;

function hash(x: number, y: number): number {
  const mixed = Math.imul(x * 374761393 + y * 668265263, 1274126177);
  return ((mixed ^ (mixed >>> 15)) >>> 0) / 4294967296;
}

/** Gładki szum od -1 do 1. */
function noise(x: number, y: number): number {
  const left = Math.floor(x);
  const top = Math.floor(y);
  const ease = (value: number) => value * value * (3 - 2 * value);
  const u = ease(x - left);
  const v = ease(y - top);
  const upper = hash(left, top) * (1 - u) + hash(left + 1, top) * u;
  const lower = hash(left, top + 1) * (1 - u) + hash(left + 1, top + 1) * u;
  return (upper * (1 - v) + lower * v) * 2 - 1;
}

/** Jasność w punkcie od 0 do 1. Światło pada z góry, lekko z lewej. */
function light(x: number, y: number, time: number): number {
  const drift = noise(x * 0.22 - time * 0.5, y * 0.3) + 0.5 * noise(x * 0.5 + time * 0.35, y * 0.6);
  let brightest = 0;
  for (const [index, puff] of PUFFS.entries()) {
    const radius = puff.r * (1 + 0.035 * Math.sin(time * 0.7 + index * 1.9));
    const dx = (x - puff.x) / radius;
    const dy = (y - puff.y) / radius;
    const inside = 1 - dx * dx - dy * dy + 0.16 * drift;
    if (inside <= 0) continue;
    const shade = 0.42 + 0.3 * Math.sqrt(inside) - 0.42 * dy - 0.16 * dx + 0.1 * drift;
    brightest = Math.max(brightest, shade * Math.min(1, inside * 4));
  }
  return Math.min(1, brightest * Math.min(1, Math.max(0, (BASE - y) / 2.2)));
}

/** Jedna klatka: `ROWS` wierszy po `COLUMNS` znaków, `time` w sekundach. */
export function drawCloud(time: number): string {
  const rows: string[] = [];
  for (let row = 0; row < ROWS; row++) {
    let line = '';
    for (let column = 0; column < COLUMNS; column++) {
      const value = light(column + 0.5, (row + 0.5) * ASPECT, time);
      line += RAMP[Math.min(RAMP.length - 1, Math.floor(value * RAMP.length))];
    }
    rows.push(line);
  }
  return rows.join('\n');
}
