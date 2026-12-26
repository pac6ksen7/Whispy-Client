<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';

  import { app } from '../app.svelte';
  import { LOGO } from '../cloud/cloud';
  import { t } from '../i18n/index.svelte';
  import Icon from './Icon.svelte';
  import TabBar from './TabBar.svelte';

  const current = getCurrentWindow();
  const run = (action: () => Promise<void>) => () => action().catch((error) => app.fail(error));
</script>

<header data-tauri-drag-region>
  <pre class="logo" aria-hidden="true">{LOGO.join('\n')}</pre>

  {#if app.firstRun}<span></span>{:else}<TabBar />{/if}

  <div class="controls">
    <button aria-label={t('window.minimize')} onclick={run(() => current.minimize())}>
      <Icon name="minimize" />
    </button>
    <button
      aria-label={t(app.maximized ? 'window.restore' : 'window.maximize')}
      onclick={run(() => current.toggleMaximize())}
    >
      <Icon name={app.maximized ? 'copy' : 'maximize'} />
    </button>
    <button aria-label={t('window.close')} onclick={run(() => current.close())}>
      <Icon name="close" />
    </button>
  </div>
</header>

<style>
  header {
    position: absolute;
    z-index: 20;
    inset: 0 0 auto;
    height: var(--bar-height);
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: stretch;
    background: var(--bg);
    border-bottom: 2px solid var(--line);
  }

  /* Kliknięcia przechodzą do paska, żeby dało się za logo przeciągać okno. */
  .logo {
    align-self: center;
    margin: 0 0 0 12px;
    font: inherit;
    font-size: 9px;
    line-height: 9px;
    pointer-events: none;
  }

  .controls {
    justify-self: end;
    display: flex;
  }

  button {
    position: relative;
    display: grid;
    place-items: center;
    width: 46px;
    color: var(--text-soft);
  }

  button::before {
    content: '';
    position: absolute;
    inset: 0;
    background: var(--raised);
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }

  button > :global(*) {
    position: relative;
  }

  button:hover {
    color: var(--text);
  }

  button:hover::before {
    opacity: 1;
  }

  button:focus-visible {
    outline-offset: -4px;
  }
</style>
