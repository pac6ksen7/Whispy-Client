import { describe, expect, it } from 'vitest';

import { COLUMNS, drawCloud, LOGO, ROWS } from './cloud';

describe('chmurka ASCII', () => {
  it('zawsze ma ten sam rozmiar i nie dotyka brzegów', () => {
    for (let time = 0; time < 120; time += 1.7) {
      const rows = drawCloud(time).split('\n');
      expect(rows).toHaveLength(ROWS);
      expect(rows.every((row) => row.length === COLUMNS)).toBe(true);
      expect(rows.every((row) => row.startsWith(' ') && row.endsWith(' '))).toBe(true);
      expect(rows[0]?.trim()).toBe('');
      expect(rows.at(-1)?.trim()).toBe('');
    }
  });

  it('porusza się', () => {
    expect(drawCloud(1)).not.toBe(drawCloud(0));
  });

  it('logo ma wiersze równej długości', () => {
    expect(new Set(LOGO.map((row) => row.length)).size).toBe(1);
  });
});
