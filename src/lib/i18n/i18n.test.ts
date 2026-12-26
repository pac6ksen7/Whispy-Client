import { describe, expect, it } from 'vitest';

import en from './en.json';
import { format, formatSize, type Entry } from './format';
import pl from './pl.json';

const dictionaries: Record<string, Record<string, Entry>> = { pl, en };

const forms = (entry: Entry) => (typeof entry === 'string' ? [entry] : Object.values(entry));
const placeholders = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe('odmiana', () => {
  const mods = { one: '{n} mod', few: '{n} mody', many: '{n} modów', other: '{n} moda' };

  it.each([
    [0, '0 modów'],
    [1, '1 mod'],
    [2, '2 mody'],
    [4, '4 mody'],
    [5, '5 modów'],
    [12, '12 modów'],
    [21, '21 modów'],
    [22, '22 mody'],
    [112, '112 modów'],
  ])('polski: %i', (n, expected) => {
    expect(format(mods, 'pl', { n })).toBe(expected);
  });

  it('angielski', () => {
    const entry = { one: '{n} mod', other: '{n} mods' };
    expect(format(entry, 'en', { n: 1 })).toBe('1 mod');
    expect(format(entry, 'en', { n: 0 })).toBe('0 mods');
  });
});

it.each([
  [0, '0 kB', '0 kB'],
  [38_240_000, '38 MB', '38 MB'],
  [1_240_000_000, '1,2 GB', '1.2 GB'],
])('rozmiar %i', (bytes, polish, english) => {
  expect(formatSize(bytes, 'pl')).toBe(polish.replace(' ', '\u00a0'));
  expect(formatSize(bytes, 'en')).toBe(english.replace(' ', '\u00a0'));
});

describe('słowniki', () => {
  it('mają te same klucze', () => {
    expect(Object.keys(en).sort()).toEqual(Object.keys(pl).sort());
  });

  it('nie mają pustych tekstów', () => {
    for (const dictionary of Object.values(dictionaries)) {
      for (const [key, entry] of Object.entries(dictionary)) {
        for (const text of forms(entry)) expect(text.trim(), key).not.toBe('');
      }
    }
  });

  it('mają te same parametry', () => {
    for (const [key, entry] of Object.entries(dictionaries.pl!)) {
      const expected = placeholders(forms(entry)[0]!);
      for (const text of forms(dictionaries.en![key]!)) {
        expect(placeholders(text), key).toEqual(expected);
      }
    }
  });

  it('mają wszystkie formy liczby', () => {
    for (const [language, dictionary] of Object.entries(dictionaries)) {
      const needed = new Intl.PluralRules(language).resolvedOptions().pluralCategories;
      for (const [key, entry] of Object.entries(dictionary)) {
        if (typeof entry === 'string') continue;
        for (const category of needed) expect(entry, `${language}: ${key}`).toHaveProperty(category);
      }
    }
  });
});
