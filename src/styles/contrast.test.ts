import { describe, expect, it } from 'vitest';

import tokens from './tokens.css?raw';

function gray(name: string): number {
  const found = new RegExp(`--${name}: #([0-9a-f]{2})\\1\\1;`).exec(tokens)?.[1];
  if (!found) throw new Error(`--${name} nie jest szarością`);
  return parseInt(found, 16);
}

function luminance(value: number): number {
  const channel = value / 255;
  return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
}

function contrast(first: number, second: number): number {
  const [low, high] = [luminance(first), luminance(second)].sort((a, b) => a - b);
  return (high! + 0.05) / (low! + 0.05);
}

describe('kontrast tekstu co najmniej 4,5:1', () => {
  it.each([
    ['text', 'raised'],
    ['text-soft', 'raised'],
    ['text', 'line'],
    ['text-soft', 'bg'],
    ['text-off', 'bg'],
  ])('%s na %s', (text, surface) => {
    expect(contrast(gray(text), gray(surface))).toBeGreaterThanOrEqual(4.5);
  });

  it('obramowanie wyłączonego elementu ma co najmniej 3:1', () => {
    expect(contrast(gray('border-off'), gray('bg'))).toBeGreaterThanOrEqual(3);
  });
});
