/**
 * Podgląd interfejsu w zwykłej przeglądarce, bez Tauri. Silnik Chromium jest też w WebView2
 * na Windowsie. Nie trafia do zbudowanego programu.
 */
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';

import type { Bootstrap, GameVersion, ModEntry, ModHit, ModList, Profile, Progress } from '../src/lib/ipc';

const query = new URLSearchParams(location.search);

const version = (id: string, status: GameVersion['status'], java: number): GameVersion => ({
  id,
  status,
  size: 812_000_000,
  loader: '0.20.1',
  java,
  mods: ['Sodium', 'Sodium Extra', "Reese's Sodium Options", 'Fabric API'].map((title) => ({
    projectId: title,
    slug: title,
    title,
    version: '0.9.4',
  })),
  missingMods: ['In-Game Account Switcher'],
});

const bootstrap: Bootstrap = {
  firstRun: query.has('first'),
  settings: {
    language: query.get('lang') === 'pl' ? 'pl' : 'en',
    animations: true,
    gameVersion: '1.21.11',
    profiles: {},
    memoryGb: null,
    afterLaunch: 'hide',
    collector: 'auto',
    javaArgs: '',
  },
  gameVersions: [
    version('26.2', 'none', 25),
    version('1.21.11', 'ready', 21),
    version('1.21.4', 'partial', 21),
  ],
  profiles: [
    { id: '26.2', name: '', version: '26.2' },
    { id: '1.21.11', name: '', version: '1.21.11' },
    { id: '1.21.11-serwer', name: 'Serwer ze znajomymi', version: '1.21.11' },
    { id: '1.21.4', name: '', version: '1.21.4' },
  ],
  appVersion: '0.1.0',
  memory: { minGb: 2, maxGb: 13, automaticGb: 4, manyModsGb: 6, comfortableGb: 7 },
  simpleEffects: query.has('simple'),
  dataFolder: '/home/ja/.local/share/whispy-client',
  needsProbe: false,
  games: { running: query.has('gra'), crash: query.has('crash') ? { version: '26.2', cause: 'mods', details: ['Mod X requires Y, which is missing!'] } : null },
};

const entry = (title: string, issues: ModEntry['issues'] = []): ModEntry => ({
  file: `${title}.jar`,
  projectId: title,
  title,
  version: '1.4.2',
  iconUrl: null,
  enabled: true,
  issues,
});

let list: ModList = {
  base: ['Sodium', 'Sodium Extra', "Reese's Sodium Options", 'Fabric API'].map((title) => entry(title)),
  mods: [
    entry('Iris Shaders'),
    entry('Mod Menu', [{ kind: 'missing', other: 'Text Placeholder API' }]),
    entry('Zoomify', [{ kind: 'game', other: 'minecraft' }]),
  ],
};
list.base.push({ ...entry('In-Game Account Switcher'), projectId: 'cudtvDnd' });

const hits: ModHit[] = Array.from({ length: 45 }, (_, index) => ({
  projectId: `mod-${index}`,
  title: `Przykładowy mod ${index + 1}`,
  author: 'autor',
  description: 'Opis moda, który bywa długi i wtedy zajmuje dwa wiersze, a reszta jest ucinana.',
  downloads: Math.round(2 ** (27 - index / 2)),
  iconUrl: null,
}));

const wait = (time: number) => new Promise((resolve) => setTimeout(resolve, time));

/** Polecenia dotyczące profili i modów. */
async function content(command: string, data: Record<string, never>): Promise<unknown> {
  const { id, name, version, project, file, files, enabled, query } = data as unknown as {
    id: string; name: string; version: string; project: string; file: string;
    files: string[]; enabled: boolean; query: { offset: number; text: string };
  };
  const change = (key: 'base' | 'mods', work: (mods: ModEntry[]) => ModEntry[]) =>
    (list = { ...list, [key]: work(list[key]) });
  const toggle = (match: (mod: ModEntry) => boolean) => (mods: ModEntry[]) =>
    mods.map((mod) => (match(mod) ? { ...mod, enabled } : mod));
  const add = (profile: Profile) => {
    if (bootstrap.profiles.some((other) => other.name === name)) throw { code: 'nameTaken', detail: '' };
    bootstrap.profiles = [...bootstrap.profiles, profile];
    return profile;
  };
  switch (command) {
    case 'profiles': return bootstrap.profiles;
    case 'create_profile': return add({ id: `${version}-${name}`, name, version });
    case 'duplicate_profile': await wait(800); return add({ id: `${id}-${name}`, name, version: '1.21.11' });
    case 'rename_profile':
      bootstrap.profiles = bootstrap.profiles.map((item) => (item.id === id ? { ...item, name } : item));
      return null;
    case 'profile_contents': return { size: 1_240_000_000, worlds: 3 };
    case 'remove_profile':
      bootstrap.profiles = bootstrap.profiles.filter((item) => item.id !== id);
      return null;
    case 'profile_sizes':
      return bootstrap.profiles.map(({ id }, index) => ({
        id, size: 180_000_000 + index * 9e6, worlds: index, worldsSize: index * 410_000_000,
        unreadable: index === 3 ? '/media/dysk/gra' : null,
      }));
    case 'choose_backup_target': return '/home/ja/Whispy kopia.whispy';
    case 'choose_backup': return '/home/ja/Whispy kopia.whispy';
    case 'inspect_backup':
      return {
        path: '/home/ja/Whispy kopia.whispy', created: Date.now(), settings: true,
        profiles: bootstrap.profiles.map((item, index) => ({ ...item, index, supported: true, mods: 5 + index, worlds: index, size: 2e8 })),
      };
    case 'save_backup': case 'restore_backup': {
      const { progress } = data as unknown as { progress: { onmessage: (percent: number) => void } };
      cancelled = false;
      for (let percent = 0; percent <= 100; percent += 4) {
        if (cancelled) throw { code: 'cancelled', detail: '' };
        progress.onmessage(percent);
        await wait(80);
      }
      if (command === 'save_backup') return { size: 1_320_000_000, skipped: ['config/jakis-mod.json'] };
      return { profiles: bootstrap.profiles, settings: bootstrap.settings, settingsFailed: false, renamed: ['config/a?.txt → a_.txt'], skipped: [], javaArgs: null };
    }
    case 'cancel_backup': cancelled = true; return null;
    case 'profile_mods': return list;
    case 'mod_updates': return ['Iris Shaders.jar', 'Mod Menu.jar'];
    case 'update_mods': await wait(800); return list;
    case 'enable_mod': return change('mods', toggle((mod) => mod.file === file));
    case 'enable_base_mod': return change('base', toggle((mod) => mod.projectId === project));
    case 'remove_mod': return change('mods', (mods) => mods.filter((mod) => mod.file !== file));
    case 'add_mod': await wait(600); return change('mods', (mods) => [...mods, entry(project)]);
    case 'add_mod_files': return change('mods', (mods) => [...mods, ...files.map((name) => entry(name))]);
    case 'search_mods': {
      await wait(300);
      const found = hits.filter(({ title }) => title.includes(query.text));
      return { hits: found.slice(query.offset, query.offset + 20), total: found.length };
    }
    default: return undefined;
  }
}

/** Udawane pobieranie: 6 sekund, z przerwaniem. */
let cancelled = false;
async function install(id: string, send: (progress: Progress) => void) {
  cancelled = false;
  const total = 620_000_000;
  for (let step = 0; step <= 48; step++) {
    if (cancelled) throw { code: 'cancelled', detail: '' };
    const phase = step < 4 ? 'preparing' : step < 8 ? 'checking' : 'downloading';
    send({ phase, done: (total * Math.max(0, step - 8)) / 40, total, speed: 103_000_000 });
    await new Promise((resolve) => setTimeout(resolve, 125));
  }
  setStatus(id, 'ready');
}

function setStatus(id: string, status: GameVersion['status']) {
  bootstrap.gameVersions = bootstrap.gameVersions.map((item) =>
    item.id === id ? { ...item, status } : item,
  );
}

mockWindows('main');
mockIPC(async (command, payload) => {
  const answer = await content(command, (payload ?? {}) as Record<string, never>);
  if (answer !== undefined) return answer;
  if (command === 'bootstrap') return bootstrap;
  if (command === 'update_settings') return (payload as { settings: unknown }).settings;
  if (command === 'game_versions') return bootstrap.gameVersions;
  if (command === 'cancel_install') cancelled = true;
  if (command === 'removal_size') return 356_000_000;
  if (command === 'remove_version') setStatus((payload as { version: string }).version, 'none');
  if (command === 'install_version') {
    const { version, progress } = payload as {
      version: string;
      progress: { onmessage: (progress: Progress) => void };
    };
    return install(version, (update) => progress.onmessage(update));
  }
  if (command === 'check_java_args' && !/^(-\S+\s*)*$/.test((payload as { args: string }).args)) {
    throw { code: 'badJavaArgs', detail: '' };
  }
  if (command === 'memory_for') {
    return { gb: 4, freeGb: 5.1, isLow: query.has('low'), wantedGb: query.has('many') ? 6 : null };
  }
  if (command === 'play') return new Promise((resolve) => setTimeout(resolve, 3000));
  if (command === 'games_changed') return new Promise((resolve) => setTimeout(() => resolve({ running: false, crash: null }), 4000));
  if (command === 'plugin:window|is_maximized') return false;
  if (command === 'plugin:window|is_focused') return true;
  if (command === 'plugin:event|listen') return 1;
  return null;
});

await import('../src/main');
