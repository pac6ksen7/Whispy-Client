import { app } from './app.svelte';
import { focus } from './focus';
import { installs } from './installs.svelte';
import { ipc, isAppError, type Assigned, type Bootstrap, type Crash, type Profile } from './ipc';

/** Uruchomione gry. Może działać kilka naraz, ale startują pojedynczo. */
class Game {
  #starting = $state(false);
  #running = $state(false);
  #watching = false;
  /** Awaria, której użytkownik jeszcze nie zamknął. */
  crash = $state.raw<Crash | null>(null);
  /** Ile sekund trwa już uruchamianie gry. */
  seconds = $state(0);

  /** Pytanie przed startem, bo brakuje wolnej pamięci. */
  shortage = $state.raw<{ profile: Profile; memory: Assigned } | null>(null);
  /** „Graj” traci fokus, gdy jest nieaktywne, więc po pytaniu trzeba go oddać. */
  #opener: Element | null = null;

  get state(): 'idle' | 'starting' | 'running' {
    if (this.#starting) return 'starting';
    return this.#running ? 'running' : 'idle';
  }

  init({ games }: Bootstrap): void {
    this.crash = games.crash;
    if (games.running) void this.#watch();
  }

  /** `anyway` uruchamia grę mimo małej ilości wolnej pamięci. */
  async play(profile: Profile, anyway = false): Promise<void> {
    if (this.#starting) return;
    this.crash = null;
    this.#opener = document.activeElement;
    this.#starting = true;
    try {
      const memory = anyway ? null : await this.memoryFor(profile);
      if (memory?.isLow) this.shortage = { profile, memory };
      else if (await this.#start(profile)) void this.#watch();
    } catch (error) {
      app.fail(error);
    }
    this.#starting = false;
  }

  async closeShortage(): Promise<void> {
    this.shortage = null;
    await focus(this.#opener);
  }

  /** `null`, gdy brakuje plików gry. Wtedy powie o tym dopiero start. */
  async memoryFor({ id }: Profile): Promise<Assigned | null> {
    try {
      return await ipc.memoryFor(id);
    } catch {
      return null;
    }
  }

  /**
   * Brakujące pliki dociąga od razu, więc do gry wystarczy jedno kliknięcie. Zwraca `false`,
   * gdy użytkownik przerwał pobieranie albo się ono nie udało.
   */
  async #start({ id, version }: Profile): Promise<boolean> {
    try {
      await this.#launch(id);
    } catch (error) {
      if (!isAppError(error) || error.code !== 'missingFiles') throw error;
      if (!(await installs.start(version))) return false;
      await this.#launch(id);
    }
    return true;
  }

  /** Kończy się w chwili, gdy gra się wczyta. Do tego czasu odlicza sekundy. */
  async #launch(id: string): Promise<void> {
    const started = performance.now();
    const count = () => (this.seconds = Math.floor((performance.now() - started) / 1000));
    count();
    const timer = setInterval(count, 200);
    try {
      await ipc.play(id);
    } finally {
      clearInterval(timer);
      this.seconds = 0;
    }
  }

  /** Śledzi gry, dopóki działa choć jedna. */
  async #watch(): Promise<void> {
    this.#running = true;
    if (this.#watching) return;
    this.#watching = true;
    try {
      while (this.#running) {
        const games = await ipc.gamesChanged({ running: true, crash: this.crash });
        this.#running = games.running;
        this.crash = games.crash;
      }
    } catch (error) {
      this.#running = false;
      app.fail(error);
    }
    this.#watching = false;
  }

  /** Błąd pokazuje okno awarii. */
  openReport(): Promise<void> {
    return ipc.openCrashReport();
  }

  async forgetCrash(): Promise<void> {
    this.crash = null;
    try {
      await ipc.forgetCrash();
    } catch (error) {
      app.fail(error);
    }
  }
}

export const game = new Game();
