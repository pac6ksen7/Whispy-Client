import { app } from './app.svelte';
import { focus } from './focus';
import { installs } from './installs.svelte';
import { ipc, isAppError, type Assigned, type Bootstrap, type Crash, type Profile } from './ipc';

/** Uruchomiona gra. Naraz działa najwyżej jedna. */
class Game {
  state = $state<'idle' | 'starting' | 'running'>('idle');
  /** Awaria, której użytkownik jeszcze nie zamknął. */
  crash = $state.raw<Crash | null>(null);

  /** Pytanie przed startem, bo brakuje wolnej pamięci. */
  shortage = $state.raw<{ profile: Profile; memory: Assigned } | null>(null);
  /** „Graj” traci fokus, gdy jest nieaktywne, więc po pytaniu trzeba go oddać. */
  #opener: Element | null = null;

  init(boot: Bootstrap): void {
    this.crash = boot.crash;
    if (boot.gameRunning) void this.#wait();
  }

  /** `anyway` uruchamia grę mimo małej ilości wolnej pamięci. */
  async play(profile: Profile, anyway = false): Promise<void> {
    if (this.state !== 'idle') return;
    this.crash = null;
    this.#opener = document.activeElement;
    this.state = 'starting';
    try {
      const memory = anyway ? null : await this.memoryFor(profile);
      if (memory?.isLow) this.shortage = { profile, memory };
      else if (await this.#start(profile)) await this.#wait();
    } catch (error) {
      app.fail(error);
    }
    this.state = 'idle';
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
      await ipc.play(id);
    } catch (error) {
      if (!isAppError(error) || error.code !== 'missingFiles') throw error;
      if (!(await installs.start(version))) return false;
      await ipc.play(id);
    }
    return true;
  }

  async #wait(): Promise<void> {
    this.state = 'running';
    try {
      this.crash = await ipc.gameEnded();
    } catch (error) {
      app.fail(error);
    }
    this.state = 'idle';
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
