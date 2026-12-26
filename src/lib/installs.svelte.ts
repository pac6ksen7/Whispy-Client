import { app } from './app.svelte';
import { size, t } from './i18n/index.svelte';
import { ipc, isAppError, type Progress } from './ipc';

/** Trwające pobieranie. Naraz działa najwyżej jedno. */
class Installs {
  /** Wersja, na której coś się dzieje. */
  version = $state<string | null>(null);
  #progress = $state.raw<Progress | null>(null);

  /** Pobieranie, a nie usuwanie. */
  readonly downloading = $derived(this.#progress !== null);

  readonly percent = $derived.by(() => {
    const progress = this.#progress;
    if (progress?.phase !== 'downloading') return 0;
    return progress.total > 0 ? Math.floor((progress.done / progress.total) * 100) : 100;
  });

  readonly status = $derived.by(() => {
    const progress = this.#progress;
    if (!progress) return '';
    if (progress.phase !== 'downloading') return t(`install.${progress.phase}`);
    const left = progress.total - progress.done;
    return left > 0
      ? t('install.downloading', { speed: size(progress.speed), left: size(left) })
      : t('install.finishing');
  });

  /** Pobiera, dokańcza albo naprawia. Zwraca `true`, gdy się udało. */
  async start(version: string): Promise<boolean> {
    if (this.version) return false;
    this.#progress = { phase: 'preparing', done: 0, total: 0, speed: 0 };
    return this.#run(version, () =>
      ipc.installVersion(version, (progress) => {
        // Ostatnia wiadomość z kanału może przyjść już po zakończeniu.
        if (this.version === version) this.#progress = progress;
      }),
    );
  }

  /**
   * Pobiera po kolei wersje, których jeszcze brakuje, zaczynając od wybranej na ekranie „Graj”.
   * Przerwane pobieranie zatrzymuje też następne.
   */
  async startAll(versions: string[]): Promise<void> {
    const missing = app.gameVersions
      .filter(({ id, status }) => versions.includes(id) && status !== 'ready')
      .map(({ id }) => id);
    const chosen = missing.filter((id) => id === app.settings.gameVersion);
    for (const id of new Set([...chosen, ...missing])) {
      if (!(await this.start(id))) return;
    }
  }

  async remove(version: string): Promise<void> {
    if (this.version) return;
    await this.#run(version, () => ipc.removeVersion(version));
  }

  async cancel(): Promise<void> {
    await ipc.cancelInstall();
  }

  async #run(version: string, work: () => Promise<void>): Promise<boolean> {
    let done = false;
    this.version = version;
    try {
      await work();
      done = true;
    } catch (error) {
      if (!isAppError(error) || error.code !== 'cancelled') app.fail(error);
    }
    try {
      app.gameVersions = await ipc.gameVersions();
    } catch (error) {
      app.fail(error);
    }
    this.version = null;
    this.#progress = null;
    return done;
  }
}

export const installs = new Installs();
