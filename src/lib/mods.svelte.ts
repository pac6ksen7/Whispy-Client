import { app } from './app.svelte';
import { ACCOUNTS, ipc, type ModEntry, type ModList } from './ipc';

/** Mody profilu, który jest wybrany w launcherze. */
class Mods {
  #profile: string | null = null;
  list = $state.raw<ModList | null>(null);
  #updates = $state.raw<string[]>([]);
  /** Projekty i pliki, na których coś się teraz dzieje. */
  working = $state.raw<string[]>([]);
  /** Pliki, które właśnie się aktualizują. */
  updating = $state.raw<string[]>([]);
  view = $state<'installed' | 'browse'>('installed');

  readonly all = $derived<ModEntry[]>([...(this.list?.base ?? []), ...(this.list?.mods ?? [])]);
  /** Włączone pliki, do których jest nowsze wydanie. */
  readonly updates = $derived(
    this.#updates.filter((name) => this.all.some(({ file, enabled }) => enabled && file === name)),
  );
  readonly hasIssues = $derived(this.all.some(({ issues }) => issues.length > 0));
  /** Czy w grze będzie można się zalogować. */
  readonly canLogIn = $derived(
    this.all.some(({ projectId, enabled }) => projectId === ACCOUNTS && enabled),
  );

  has(project: string): boolean {
    return this.all.some(({ projectId, enabled }) => projectId === project && enabled);
  }

  async load(profile: string): Promise<void> {
    if (this.#profile !== profile) {
      this.#profile = profile;
      this.list = null;
      this.#updates = [];
    }
    try {
      this.#show(profile, await ipc.profileMods(profile));
    } catch (error) {
      app.fail(error);
    }
  }

  /** Bez internetu po prostu nie pokaże przycisków aktualizacji. */
  async findUpdates(profile: string): Promise<void> {
    try {
      const updates = await ipc.modUpdates(profile);
      const list = await ipc.profileMods(profile);
      if (this.#profile === profile) this.#updates = updates;
      this.#show(profile, list);
    } catch {
      // Powód jest w dzienniku launchera.
    }
  }

  add(project: string): Promise<void> {
    return this.#run([project], (profile) => ipc.addMod(profile, project));
  }

  addFiles(files: string[]): Promise<void> {
    return this.#run(files, (profile) => ipc.addModFiles(profile, files));
  }

  enable({ file }: ModEntry, enabled: boolean): Promise<void> {
    return this.#run([file], (profile) => ipc.enableMod(profile, file, enabled));
  }

  /** Własny plik może mieć ten sam projekt i nazwę co mod podstawowy, stąd osobna metoda. */
  async enableBase({ file, projectId }: ModEntry, enabled: boolean): Promise<void> {
    if (!projectId) return;
    await this.#run([file], (profile) => ipc.enableBaseMod(profile, projectId, enabled));
  }

  remove(entry: ModEntry): Promise<void> {
    return this.#run([entry.file], (profile) => ipc.removeMod(profile, entry.file));
  }

  async update(files: string[]): Promise<void> {
    const profile = this.#profile;
    this.updating = [...this.updating, ...files];
    await this.#run(files, (id) => ipc.updateMods(id, files));
    this.updating = this.updating.filter((file) => !files.includes(file));
    if (profile) await this.findUpdates(profile);
  }

  #show(profile: string, list: ModList): void {
    if (this.#profile === profile) this.list = list;
  }

  async #run(keys: string[], work: (profile: string) => Promise<ModList>): Promise<void> {
    const profile = this.#profile;
    if (!profile) return;
    this.working = [...this.working, ...keys];
    try {
      this.#show(profile, await work(profile));
    } catch (error) {
      app.fail(error);
    }
    this.working = this.working.filter((key) => !keys.includes(key));
  }
}

export const mods = new Mods();
