import en from './en.json';
import { format, formatCompact, formatSize, type Entry, type Params } from './format';
import pl from './pl.json';

export type Language = 'pl' | 'en';
export type Key = keyof typeof pl;

export const dictionaries: Record<Language, Record<Key, Entry>> = { pl, en };

let current = $state<Language>('en');

export function setLanguage(language: Language): void {
  current = language;
  document.documentElement.lang = language;
}

/** Tekst w bieżącym języku. Użyty w komponencie odświeża się sam po zmianie języka. */
export function t(key: Key, params?: Params): string {
  return format(dictionaries[current][key], current, params);
}

export function size(bytes: number): string {
  return formatSize(bytes, current);
}

export function date(time: number): string {
  return new Date(time).toLocaleDateString(current, { dateStyle: 'long' });
}

/** Duża liczba w skrócie, na przykład „111 mln”. */
export function compact(value: number): string {
  return formatCompact(value, current);
}

/** Liczba z przecinkiem albo kropką, zależnie od języka. */
export function number(value: number): string {
  return value.toLocaleString(current);
}

/** Klucz złożony w trakcie działania, na przykład z kodu błędu z Rusta. */
export function hasKey(key: string): key is Key {
  return key in pl;
}
