<script lang="ts">
  import { untrack } from 'svelte';

  import { app } from '../app.svelte';
  import Cloud from '../cloud/Cloud.svelte';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import ProfilePicker from '../components/ProfilePicker.svelte';
  import { game } from '../game.svelte';
  import { t } from '../i18n/index.svelte';
  import type { Assigned } from '../ipc';
  import { installs } from '../installs.svelte';
  import { mods } from '../mods.svelte';
  import { enter } from '../motion';

  const ACTIONS = { ready: 'play.button', none: 'play.download', partial: 'play.resume' } as const;

  const version = $derived(app.settings.gameVersion);
  const status = $derived(app.version?.status ?? 'none');
  const downloading = $derived(installs.version === version && installs.downloading);

  const note = $derived.by(() => {
    if (downloading) return installs.status;
    if (installs.version && installs.downloading) {
      return t('play.other', { version: installs.version, percent: installs.percent });
    }
    if (game.state === 'starting' && game.seconds > 0) {
      return t('play.counting', { seconds: game.seconds });
    }
    if (game.state !== 'idle') return t(`play.${game.state}`);
    if (status === 'ready' && mods.list) {
      if (mods.hasIssues) return t('play.issues');
      if (!mods.canLogIn) return t('play.accounts');
      if (memory?.wantedGb) return t('play.memory', { gb: memory.gb, wanted: memory.wantedGb });
    }
    return t(`play.${status}`);
  });

  $effect(() => {
    const profile = app.profile?.id;
    if (profile && status === 'ready') untrack(() => void mods.load(profile));
  });

  // Obok działającej gry można uruchomić drugą, ale nie zmieniać plików, z których korzysta.
  const blocked = $derived(
    installs.version !== null ||
      game.state === 'starting' ||
      (game.state === 'running' && status !== 'ready'),
  );

  /** Podpowiedź dla profilu z wieloma modami, któremu brakuje wolnej pamięci na większy przydział. */
  let memory = $state.raw<Assigned | null>(null);

  // Po powrocie do okna liczy się od nowa, bo ktoś mógł właśnie zamknąć inne programy.
  $effect(() => {
    const { profile } = app;
    const ready = status === 'ready' && app.focused;
    void app.settings.memoryGb;
    let current = true;
    if (profile && ready) {
      void game.memoryFor(profile).then((next) => {
        if (current) memory = next;
      });
    }
    return () => (current = false);
  });

  function start() {
    if (status !== 'ready') void installs.start(version);
    else if (app.profile) void game.play(app.profile);
  }

  /** Drugie kliknięcie szybkiego dwukliku w „Pobierz” trafia już w „Anuluj”. */
  function cancel(event: MouseEvent) {
    if (event.detail < 2) void installs.cancel();
  }
</script>

<div class="play">
  <Cloud />
  <div class="row">
    <ProfilePicker />
    <div class="start">
      {#if downloading}
        <div class="progress" in:enter={{ scale: 0.92 }}>
          <ProgressBar
            class="big"
            label={t('install.progress', { version })}
            percent={installs.percent}
          />
          <Button class="cancel" aria-label={t('install.cancel')} onclick={cancel}>
            <Icon name="close" />
          </Button>
        </div>
      {:else}
        <Button
          class="big"
          disabled={blocked}
          aria-describedby="play-note"
          onclick={start}
        >
          {t(ACTIONS[status])}
        </Button>
      {/if}
    </div>
  </div>
  <p id="play-note">{note}</p>
  <!-- Postęp i sekundy zmieniają się zbyt często, żeby czytnik ekranu miał je odczytywać. -->
  <p class="hidden" role="status">{game.state === 'idle' ? '' : t(`play.${game.state}`)}</p>
</div>

<style>
  .play {
    height: 100%;
    padding-top: var(--bar-height);
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 16px;
  }

  .row {
    display: flex;
    gap: 10px;
    margin-top: 8px;
  }

  .start {
    display: grid;
    width: 212px;
  }

  .start :global(.big) {
    height: 56px;
    font-size: 27px;
  }

  .progress {
    display: grid;
    grid-template-columns: 1fr 56px;
    gap: 10px;
  }

  .progress :global(.cancel) {
    height: 56px;
    padding: 0;
  }

  p {
    color: var(--text-soft);
  }

  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
