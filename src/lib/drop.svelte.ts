import { getCurrentWebview } from '@tauri-apps/api/webview';

import { app } from './app.svelte';
import { backup } from './backup.svelte';
import { mods } from './mods.svelte';

const isJar = (path: string) => path.toLowerCase().endsWith('.jar');
const isBackup = (path: string) => path.toLowerCase().endsWith('.whispy');

/** Na ekranie powitalnym nie ma jeszcze profili, a otwarte okno zniknęłoby razem z ekranem. */
const takesMods = () => !app.firstRun && !document.querySelector('dialog[open]');

/** Pliki przeciągane na okno. */
class Drop {
  /** Co jest teraz przeciągane nad oknem. */
  active = $state<'mod' | 'backup' | null>(null);

  async watch(): Promise<void> {
    await getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === 'enter') this.active = this.#kind(payload.paths);
      if (payload.type === 'leave') this.active = null;
      if (payload.type === 'drop') void this.#accept(payload.paths);
    });
  }

  #kind(paths: string[]): 'mod' | 'backup' | null {
    if (paths.some(isBackup)) return backup.available ? 'backup' : null;
    return paths.some(isJar) && takesMods() ? 'mod' : null;
  }

  async #accept(paths: string[]): Promise<void> {
    this.active = null;
    const copy = paths.find(isBackup);
    if (copy) {
      await backup.open(copy);
      return;
    }
    if (!takesMods()) return;
    const jars = paths.filter(isJar);
    if (!app.profile || paths.length === 0) return;
    if (jars.length === 0) {
      app.fail({ code: 'notAMod', detail: paths.join('\n') });
      return;
    }
    app.open('mods');
    mods.view = 'installed';
    await mods.load(app.profile.id);
    await mods.addFiles(jars);
  }
}

export const drop = new Drop();
