export type Plural = Partial<Record<Intl.LDMLPluralRule, string>> & { other: string };
export type Entry = string | Plural;
export type Params = Record<string, string | number>;

const rules = new Map<string, Intl.PluralRules>();

function pluralRules(language: string): Intl.PluralRules {
  let found = rules.get(language);
  if (!found) {
    found = new Intl.PluralRules(language);
    rules.set(language, found);
  }
  return found;
}

/** Rozmiar w jednostkach dziesiętnych, tak jak podają go dyski i przeglądarki: „1,2 GB”. */
export function formatSize(bytes: number, language: string): string {
  const [unit, divisor] =
    bytes >= 1e9 ? ['GB', 1e9] : bytes >= 1e6 ? ['MB', 1e6] : (['kB', 1e3] as const);
  const value = bytes / divisor;
  const maximumFractionDigits = value < 10 ? 1 : 0;
  return `${value.toLocaleString(language, { maximumFractionDigits })}\u00a0${unit}`;
}

/** Duża liczba w skrócie: „950”, „15 tys.”, „1,2 mln”. */
export function formatCompact(value: number, language: string): string {
  return value.toLocaleString(language, { notation: 'compact', maximumFractionDigits: 1 });
}

/**
 * Podstawia `{nazwa}` w tekście. Wpis z formami liczby wybiera odmianę po parametrze `n`,
 * według reguł danego języka: „1 mod, 2 mody, 5 modów”.
 */
export function format(entry: Entry, language: string, params: Params = {}): string {
  const text =
    typeof entry === 'string'
      ? entry
      : (entry[pluralRules(language).select(Number(params.n ?? 0))] ?? entry.other);
  return text.replace(/\{(\w+)\}/g, (match, name: string) => {
    const value = params[name];
    if (value === undefined) return match;
    return typeof value === 'number' ? value.toLocaleString(language) : value;
  });
}
