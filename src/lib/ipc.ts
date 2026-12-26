import { Channel, invoke } from '@tauri-apps/api/core';

import type { Language } from './i18n/index.svelte';

export interface Settings {
  language: Language;
  animations: boolean;
  gameVersion: string;
  /** Ostatnio wybrany profil każdej wersji gry. */
  profiles: Record<string, string>;
  /** Pamięć dla Minecrafta w GB. `null` oznacza przydział automatyczny. */
  memoryGb: number | null;
  /** Co robi launcher, gdy gra się wczyta. */
  afterLaunch: AfterLaunch;
  /** Sposób odśmiecania pamięci w Javie. */
  collector: Collector;
  /** Własne argumenty Javy, tak jak je wpisano. */
  javaArgs: string;
}

export type Collector = 'auto' | 'g1' | 'zgc';

export type AfterLaunch = 'hide' | 'keep' | 'close';

/** Stan uruchomionych gier. */
export interface Games {
  /** Działa co najmniej jedna. */
  running: boolean;
  /** Awaria, której użytkownik jeszcze nie zamknął. */
  crash: Crash | null;
}

export interface Crash {
  version: string;
  cause: 'memory' | 'mods' | 'graphics' | 'java' | 'unknown';
  /** Powód podany przez Fabric albo Minecrafta, po angielsku. */
  details: string[];
}

export interface Memory {
  minGb: number;
  maxGb: number;
  automaticGb: number;
  /** Dla profilu, który ma ponad 80 modów. */
  manyModsGb: number;
  /** Powyżej tej wartości gra dostaje ponad połowę pamięci komputera. */
  comfortableGb: number;
}

/** Pamięć dla jednego uruchomienia gry. */
export interface Assigned {
  gb: number;
  freeGb: number;
  /** Po uruchomieniu gry dla systemu zostałyby mniej niż 2 GB. */
  isLow: boolean;
  /** Tyle dostałby profil z wieloma modami, gdyby było więcej wolnej pamięci. */
  wantedGb: number | null;
}

export interface BaseMod {
  projectId: string;
  slug: string;
  title: string;
  version: string;
}

export interface GameVersion {
  id: string;
  status: 'none' | 'partial' | 'ready';
  /** Bajty wszystkich plików wersji, także wspólnych z innymi wersjami. */
  size: number;
  loader: string;
  java: number;
  mods: BaseMod[];
  /** Mody podstawowe bez wydania dla tej wersji gry. */
  missingMods: string[];
}

export interface Profile {
  id: string;
  /** Pusta nazwa to profil domyślny. */
  name: string;
  version: string;
}

export interface ModIssue {
  /** Ostatnie dwa: mod do innej wersji gry i plik, który nie jest modem Fabric. */
  kind: 'missing' | 'version' | 'conflict' | 'game' | 'notAMod';
  other: string;
}

export interface ModEntry {
  file: string;
  projectId: string | null;
  title: string;
  version: string;
  iconUrl: string | null;
  enabled: boolean;
  issues: ModIssue[];
}

/** Projekt In-Game Account Switchera w Modrinth. */
export const ACCOUNTS = 'cudtvDnd';

export interface ModList {
  base: ModEntry[];
  mods: ModEntry[];
}

export const SORTS = ['relevance', 'downloads', 'newest', 'updated'] as const;
export type Sort = (typeof SORTS)[number];

export interface ModQuery {
  text: string;
  category: string | null;
  sort: Sort;
  offset: number;
}

export interface ModHit {
  projectId: string;
  title: string;
  author: string;
  description: string;
  downloads: number;
  iconUrl: string | null;
}

export interface Progress {
  phase: 'preparing' | 'checking' | 'downloading';
  done: number;
  total: number;
  /** Bajty na sekundę. */
  speed: number;
}

/** Ile zajmie profil w kopii zapasowej. Światy są liczone osobno. */
export interface ProfileSize {
  id: string;
  size: number;
  worlds: number;
  worldsSize: number;
  /** Plik albo folder, przez który tego profilu nie da się zapisać. */
  unreadable: string | null;
}

export interface BackupPreview {
  path: string;
  /** Milisekundy od 1970 roku. */
  created: number;
  profiles: {
    index: number;
    /** Pusta nazwa to profil domyślny. */
    name: string;
    version: string;
    /** Czy launcher zna tę wersję gry. */
    supported: boolean;
    mods: number;
    worlds: number;
    size: number;
  }[];
  /** Czy w kopii są ustawienia launchera. */
  settings: boolean;
}

export interface Saved {
  size: number;
  /** Pliki z danymi logowania i takie, których nie dało się odczytać. */
  skipped: string[];
}

export interface Restored {
  profiles: Profile[];
  /** `null`, gdy ustawień nie było w kopii albo ich nie wybrano. */
  settings: Settings | null;
  settingsFailed: boolean;
  /** Pliki, które dostały inną nazwę, bo ten system nie pozwala na oryginalną. */
  renamed: string[];
  /** Pliki z danymi logowania, których launcher nie przywraca. */
  skipped: string[];
  /** Argumenty Javy z kopii, których launcher nie włączył sam. */
  javaArgs: string | null;
}

export interface Bootstrap {
  /** Launcher działa na tym komputerze pierwszy raz. */
  firstRun: boolean;
  settings: Settings;
  gameVersions: GameVersion[];
  profiles: Profile[];
  appVersion: string;
  memory: Memory;
  /** Słaby komputer, na którym interfejs działa bez ozdób. */
  simpleEffects: boolean;
  dataFolder: string;
  needsProbe: boolean;
  games: Games;
}

export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AppError {
  code: string;
  detail: string;
}

export function isAppError(value: unknown): value is AppError {
  return typeof value === 'object' && value !== null && 'code' in value && 'detail' in value;
}

export const ipc = {
  bootstrap: () => invoke<Bootstrap>('bootstrap'),
  updateSettings: (settings: Settings) => invoke<Settings>('update_settings', { settings }),
  /** Błąd oznacza, że Java by ich nie przyjęła. */
  checkJavaArgs: (args: string) => invoke<void>('check_java_args', { args }),
  openDataFolder: () => invoke<void>('open_data_folder'),
  gameVersions: () => invoke<GameVersion[]>('game_versions'),
  installVersion: (version: string, onprogress: (progress: Progress) => void) =>
    invoke<void>('install_version', { version, progress: new Channel(onprogress) }),
  cancelInstall: () => invoke<void>('cancel_install'),
  removalSize: (version: string) => invoke<number>('removal_size', { version }),
  removeVersion: (version: string) => invoke<void>('remove_version', { version }),
  memoryFor: (profile: string) => invoke<Assigned>('memory_for', { profile }),
  /** Kończy się, gdy gra się wczyta albo skończy wcześniej. */
  play: (profile: string) => invoke<void>('play', { profile }),
  gamesChanged: (known: Games) => invoke<Games>('games_changed', { known }),
  openCrashReport: () => invoke<void>('open_crash_report'),
  forgetCrash: () => invoke<void>('forget_crash'),
  profiles: () => invoke<Profile[]>('profiles'),
  createProfile: (name: string, version: string) =>
    invoke<Profile>('create_profile', { name, version }),
  renameProfile: (id: string, name: string) => invoke<void>('rename_profile', { id, name }),
  duplicateProfile: (id: string, name: string) =>
    invoke<Profile>('duplicate_profile', { id, name }),
  profileContents: (id: string) =>
    invoke<{ size: number; worlds: number }>('profile_contents', { id }),
  removeProfile: (id: string) => invoke<void>('remove_profile', { id }),
  openProfileFolder: (id: string) => invoke<void>('open_profile_folder', { id }),
  searchMods: (version: string, query: ModQuery) =>
    invoke<{ hits: ModHit[]; total: number }>('search_mods', { version, query }),
  profileMods: (profile: string) => invoke<ModList>('profile_mods', { profile }),
  addMod: (profile: string, project: string) => invoke<ModList>('add_mod', { profile, project }),
  addModFiles: (profile: string, files: string[]) =>
    invoke<ModList>('add_mod_files', { profile, files }),
  enableMod: (profile: string, file: string, enabled: boolean) =>
    invoke<ModList>('enable_mod', { profile, file, enabled }),
  enableBaseMod: (profile: string, project: string, enabled: boolean) =>
    invoke<ModList>('enable_base_mod', { profile, project, enabled }),
  removeMod: (profile: string, file: string) => invoke<ModList>('remove_mod', { profile, file }),
  /** Nazwy plików, do których jest nowsze wydanie. */
  modUpdates: (profile: string) => invoke<string[]>('mod_updates', { profile }),
  updateMods: (profile: string, files: string[]) =>
    invoke<ModList>('update_mods', { profile, files }),
  profileSizes: () => invoke<ProfileSize[]>('profile_sizes'),
  /** Oba systemowe okna wyboru pliku zwracają `null`, gdy użytkownik nic nie wybrał. */
  chooseBackupTarget: (title: string, name: string) =>
    invoke<string | null>('choose_backup_target', { title, name }),
  chooseBackup: (title: string) => invoke<string | null>('choose_backup', { title }),
  saveBackup: (
    path: string,
    choice: { profiles: string[]; worlds: boolean },
    onprogress: (percent: number) => void,
  ) => invoke<Saved>('save_backup', { path, choice, progress: new Channel(onprogress) }),
  inspectBackup: (path: string) => invoke<BackupPreview>('inspect_backup', { path }),
  restoreBackup: (
    path: string,
    /** `defaultName` to nazwa profilu domyślnego w języku interfejsu. */
    selection: { profiles: number[]; settings: boolean; defaultName: string },
    onprogress: (percent: number) => void,
  ) =>
    invoke<Restored>('restore_backup', { path, selection, progress: new Channel(onprogress) }),
  cancelBackup: () => invoke<void>('cancel_backup'),
  showBackup: (path: string) => invoke<void>('show_backup', { path }),
  showWindow: () => invoke<void>('show_window'),
  firstFrame: () => invoke<void>('first_frame'),
  probeRendering: (area: Area) => invoke<void>('probe_rendering', { area }),
};
