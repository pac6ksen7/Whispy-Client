import { ipc, type ModHit, type ModQuery, type Sort } from './ipc';

/** Wyszukiwarka Modrinth. Wyniki zostają, gdy użytkownik zajrzy do innej zakładki. */
class Browse {
  text = $state('');
  category = $state<string | null>(null);
  sort = $state<Sort>('relevance');

  hits = $state.raw<ModHit[]>([]);
  total = $state(0);
  state = $state<'loading' | 'ready' | 'failed'>('loading');

  /** Ostatnie pytanie. Odpowiedź na starsze jest pomijana. */
  #asked = '';

  /** Szuka od nowa, jeśli coś się zmieniło. `delay` czeka, aż użytkownik skończy pisać. */
  async search(version: string, delay = 0): Promise<void> {
    const query = this.#query(0);
    const key = JSON.stringify([version, query]);
    if (key === this.#asked && this.state !== 'failed') return;
    const isNew = key !== this.#asked;
    this.#asked = key;
    this.state = 'loading';
    await new Promise((resolve) => setTimeout(resolve, delay));
    if (key !== this.#asked) return;
    // Bez tego stare wyniki byłyby pod nowym pytaniem. Ponowienie po błędzie ich nie zmienia.
    if (isNew) this.hits = [];
    await this.#ask(version, this.#query(this.hits.length), this.hits);
  }

  async more(version: string): Promise<void> {
    if (this.state !== 'ready') return;
    this.state = 'loading';
    await this.#ask(version, this.#query(this.hits.length), this.hits);
  }

  #query(offset: number): ModQuery {
    return { text: this.text.trim(), category: this.category, sort: this.sort, offset };
  }

  async #ask(version: string, query: ModQuery, before: ModHit[]): Promise<void> {
    const key = this.#asked;
    try {
      const page = await ipc.searchMods(version, query);
      if (key !== this.#asked) return;
      // Kolejność w Modrinth mogła się zmienić między stronami.
      const known = new Set(before.map(({ projectId }) => projectId));
      this.hits = [...before, ...page.hits.filter(({ projectId }) => !known.has(projectId))];
      this.total = page.total;
      this.state = 'ready';
    } catch {
      if (key === this.#asked) this.state = 'failed';
    }
  }
}

export const browse = new Browse();
