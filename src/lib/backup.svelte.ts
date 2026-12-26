import { app } from './app.svelte';
import { toAppError } from './errors';
import { focus } from './focus';
import { game } from './game.svelte';
import { t } from './i18n/index.svelte';
import { installs } from './installs.svelte';
import {
  ipc,
  isAppError,
  type AppError,
  type BackupPreview,
  type ProfileSize,
  type Restored,
  type Saved,
} from './ipc';

/** Okna z wyborem pamiętają go, bo po błędzie albo anulowaniu otwierają się jeszcze raz. */
export type Step =
  | { kind: 'choose'; sizes: ProfileSize[]; profiles: string[]; worlds: boolean }
  | { kind: 'working'; saving: boolean }
  | { kind: 'saved'; path: string; saved: Saved }
  | { kind: 'preview'; backup: BackupPreview; profiles: number[]; settings: boolean }
  | { kind: 'restored'; result: Restored };

/** Okna kopii zapasowej. Naraz otwarte jest najwyżej jedno. */
class Backup {
  step = $state.raw<Step | null>(null);
  percent = $state(0);
  /** Błąd pokazuje otwarte okno. */
  error = $state.raw<AppError | null>(null);

  /** Launcher czyta rozmiary albo czeka na systemowe okno wyboru pliku. */
  waiting = $state(false);

  /** Launcher kończy to, czego nie da się przerwać w połowie. */
  cancelling = $state(false);

  /** Przycisk, od którego się zaczęło. Po zamknięciu okna wraca do niego fokus. */
  #opener: Element | null = null;

  /** Kopia i gra nie mogą używać tych samych plików jednocześnie. */
  get available(): boolean {
    return !this.waiting && this.step === null && this.blocked === null;
  }

  /** Kod błędu, który mówi, na co trzeba poczekać. */
  get blocked(): 'gameRunning' | 'busy' | null {
    if (game.state !== 'idle') return 'gameRunning';
    return installs.version === null ? null : 'busy';
  }

  close(): void {
    this.step = null;
    this.error = null;
    void focus(this.#opener);
    this.#opener = null;
  }

  cancel(): void {
    this.cancelling = true;
    void ipc.cancelBackup();
  }

  /** Pierwszy krok zapisu: co ma trafić do kopii. */
  startSaving(): Promise<void> {
    this.#opener = document.activeElement;
    return this.#wait(async () => {
      const sizes = await ipc.profileSizes();
      const profiles = sizes.filter(({ unreadable }) => unreadable === null).map(({ id }) => id);
      this.step = { kind: 'choose', sizes, profiles, worlds: true };
    });
  }

  async save(profiles: string[], worlds: boolean): Promise<void> {
    if (this.step?.kind !== 'choose') return;
    const before = { ...this.step, profiles, worlds };
    // Data w nazwie chroni poprzednią kopię przed zastąpieniem.
    const name = `${t('backup.file')} ${new Date().toLocaleDateString('sv')}`;
    const path = await this.#pick(() => ipc.chooseBackupTarget(t('backup.save.title'), name));
    if (!path) return;
    await this.#work(true, before, async (progress) => {
      const saved = await ipc.saveBackup(path, { profiles, worlds }, progress);
      return { kind: 'saved', path, saved };
    });
  }

  async chooseFile(): Promise<void> {
    this.#opener = document.activeElement;
    const path = await this.#pick(() => ipc.chooseBackup(t('backup.restore.title')));
    if (path) await this.open(path);
  }

  /** Podgląd kopii z przycisku albo przeciągniętej na okno. */
  open(path: string): Promise<void> {
    // Otwarte okno zostaje, a nad nim nie widać komunikatów.
    if (this.blocked && this.step === null) app.fail({ code: this.blocked, detail: '' });
    return this.#wait(async () => {
      const backup = await ipc.inspectBackup(path);
      const known = backup.profiles.filter(({ supported }) => supported);
      const profiles = known.map(({ index }) => index);
      this.step = { kind: 'preview', backup, profiles, settings: backup.settings };
    });
  }

  async restore(backup: BackupPreview, profiles: number[], settings: boolean): Promise<void> {
    const before: Step = { kind: 'preview', backup, profiles, settings };
    await this.#work(false, before, async (progress) => {
      const selection = { profiles, settings, defaultName: t('profiles.default') };
      const result = await ipc.restoreBackup(backup.path, selection, progress);
      if (result.settings) app.adopt(result.settings);
      await app.finishFirstRun();
      await app.reloadProfiles();
      const versions = [...new Set(result.profiles.map(({ version }) => version))];
      void installs.startAll(versions);
      return { kind: 'restored', result };
    });
  }

  async #wait(work: () => Promise<void>): Promise<void> {
    if (!this.available) return;
    this.waiting = true;
    this.error = null;
    try {
      await work();
    } catch (error) {
      app.fail(error);
      void focus(this.#opener);
    }
    this.waiting = false;
  }

  async #pick(choose: () => Promise<string | null>): Promise<string | null> {
    const button = document.activeElement;
    this.waiting = true;
    let path: string | null = null;
    try {
      path = await choose();
    } catch (error) {
      app.fail(error);
    }
    this.waiting = false;
    if (!path) void focus(button);
    return path;
  }

  /** Po błędzie albo anulowaniu wraca do okna, z którego zaczęto. */
  async #work(
    saving: boolean,
    before: Step,
    work: (progress: (percent: number) => void) => Promise<Step>,
  ): Promise<void> {
    this.percent = 0;
    this.cancelling = false;
    this.error = null;
    this.step = { kind: 'working', saving };
    try {
      this.step = await work((percent) => (this.percent = percent));
    } catch (error) {
      this.step = before;
      if (!isAppError(error) || error.code !== 'cancelled') this.error = toAppError(error);
    }
  }
}

export const backup = new Backup();
