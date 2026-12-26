import { getCurrentWindow } from '@tauri-apps/api/window';

import { toAppError } from './errors';
import { setLanguage, t } from './i18n/index.svelte';
import {
  ipc,
  type AppError,
  type Bootstrap,
  type GameVersion,
  type Memory,
  type Profile,
  type Settings,
} from './ipc';

export const TABS = ['play', 'mods', 'profiles', 'settings'] as const;
export type Tab = (typeof TABS)[number];

const REDUCED = window.matchMedia('(prefers-reduced-motion: reduce)');

class App {
  settings = $state<Settings>({
    language: 'en',
    animations: true,
    gameVersion: '',
    profiles: {},
    memoryGb: null,
    afterLaunch: 'hide',
    collector: 'auto',
    javaArgs: '',
  });
  gameVersions = $state.raw<GameVersion[]>([]);
  /** Profile wszystkich wersji gry. Każda ma co najmniej jeden. */
  profiles = $state.raw<Profile[]>([]);
  appVersion = $state('');
  memory = $state.raw<Memory>({
    minGb: 2,
    maxGb: 2,
    automaticGb: 2,
    manyModsGb: 2,
    comfortableGb: 2,
  });

  /** Na słabym komputerze chmura stoi, a ekrany tylko się przenikają. */
  simpleEffects = $state(false);
  dataFolder = $state('');

  /** Zamiast zakładek widać ekran powitalny. */
  firstRun = $state(false);

  tab = $state<Tab>('play');
  /** 1 = nowa zakładka leży na prawo od poprzedniej, -1 = na lewo. */
  direction = $state<1 | -1>(1);

  focused = $state(true);
  visible = $state(true);
  maximized = $state(false);
  reducedMotion = $state(REDUCED.matches);

  /** Pierwszy start po zmianie WebKita lub sterownika: trzeba sprawdzić, czy okno nie jest puste. */
  needsProbe = $state(false);
  error = $state.raw<AppError | null>(null);

  #saving: Promise<void> = Promise.resolve();

  /** Wersja gry wybrana na ekranie „Graj”. */
  get version(): GameVersion | undefined {
    return this.gameVersions.find(({ id }) => id === this.settings.gameVersion);
  }

  /** Profile wybranej wersji gry. */
  get versionProfiles(): Profile[] {
    return this.profiles.filter(({ version }) => version === this.settings.gameVersion);
  }

  /** Profil, który uruchomi „Graj”. */
  get profile(): Profile | undefined {
    const chosen = this.settings.profiles[this.settings.gameVersion];
    const profiles = this.versionProfiles;
    return profiles.find(({ id }) => id === chosen) ?? profiles[0];
  }

  profileName(profile: Profile): string {
    return profile.name || t('profiles.default');
  }

  async reloadProfiles(): Promise<void> {
    this.profiles = await ipc.profiles();
  }

  choose(profile: Profile): Promise<void> {
    const profiles = { ...this.settings.profiles, [profile.version]: profile.id };
    return this.save({ gameVersion: profile.version, profiles });
  }

  get motion(): boolean {
    return this.settings.animations && !this.reducedMotion;
  }

  init(boot: Bootstrap): void {
    this.firstRun = boot.firstRun;
    this.settings = boot.settings;
    this.gameVersions = boot.gameVersions;
    this.profiles = boot.profiles;
    this.appVersion = boot.appVersion;
    this.memory = boot.memory;
    this.simpleEffects = boot.simpleEffects;
    this.dataFolder = boot.dataFolder;
    this.needsProbe = boot.needsProbe;
    setLanguage(boot.settings.language);
  }

  async watchWindow(): Promise<void> {
    REDUCED.addEventListener('change', (event) => (this.reducedMotion = event.matches));

    document.addEventListener('visibilitychange', () => {
      this.visible = document.visibilityState === 'visible';
    });

    const current = getCurrentWindow();
    let known = false;
    await current.onFocusChanged(({ payload }) => {
      known = true;
      this.focused = payload;
    });
    // Okno, które system otworzył w tle, nie wyśle zdarzenia o utracie fokusu.
    const focused = await current.isFocused();
    if (!known) this.focused = focused;
    await current.onResized(async () => (this.maximized = await current.isMaximized()));
  }

  open(tab: Tab): void {
    if (tab === this.tab) return;
    this.direction = TABS.indexOf(tab) > TABS.indexOf(this.tab) ? 1 : -1;
    this.tab = tab;
  }

  /** Zmienia ustawienia od razu, bez zapisu. Dla suwaków w trakcie przeciągania. */
  preview(change: Partial<Settings>): void {
    Object.assign(this.settings, change);
    if (change.language) setLanguage(change.language);
  }

  /** Przyjmuje ustawienia, które launcher zapisał już sam, na przykład z kopii. */
  adopt(settings: Settings): void {
    this.settings = settings;
    setLanguage(settings.language);
  }

  /** Zapis ustawień oznacza, że następnym razem ekranu powitalnego już nie będzie. */
  async finishFirstRun(): Promise<void> {
    if (!this.firstRun) return;
    this.firstRun = false;
    await this.save({});
  }

  /** Zapisy idą po kolei, więc starszy nigdy nie nadpisze nowszego. */
  save(change: Partial<Settings>): Promise<void> {
    this.preview(change);
    const snapshot = $state.snapshot(this.settings);
    this.#saving = this.#saving.then(async () => {
      try {
        await ipc.updateSettings(snapshot);
      } catch (error) {
        this.fail(error);
      }
    });
    return this.#saving;
  }

  fail(error: unknown): void {
    this.error = toAppError(error);
  }
}

export const app = new App();
