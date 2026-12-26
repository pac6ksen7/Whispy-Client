<script lang="ts">
  import { app } from '../app.svelte';
  import { game } from '../game.svelte';
  import { size, t } from '../i18n/index.svelte';
  import { installs } from '../installs.svelte';
  import { ipc, type GameVersion } from '../ipc';
  import Button from './Button.svelte';
  import Confirm from './Confirm.svelte';
  import Icon from './Icon.svelte';
  import Panel from './Panel.svelte';
  import ProgressBar from './ProgressBar.svelte';
  import Row from './Row.svelte';

  let removing = $state.raw<{ version: string; bytes: number } | null>(null);
  const busy = $derived(installs.version !== null || game.state !== 'idle');
  const profiles = $derived(
    app.profiles.filter(({ version }) => version === removing?.version).length,
  );

  function describe(version: GameVersion): string {
    if (installs.version === version.id && installs.downloading) return installs.status;
    if (version.status !== 'ready') return t(`versions.${version.status}`);
    const { loader, java } = version;
    return t('versions.ready', { loader, java, size: size(version.size) });
  }

  async function askToRemove(version: string) {
    try {
      removing = { version, bytes: await ipc.removalSize(version) };
    } catch (error) {
      app.fail(error);
    }
  }

  function remove() {
    if (removing) void installs.remove(removing.version);
  }
</script>

<Panel title={t('versions.title')}>
  {#each app.gameVersions as version (version.id)}
    <Row>
      <p>
        {version.id}
        <small>{describe(version)}</small>
      </p>
      <div class="actions">
        {#if installs.version === version.id && installs.downloading}
          <ProgressBar
            class="version-progress"
            label={t('install.progress', { version: version.id })}
            percent={installs.percent}
          />
          <Button
            aria-label={t('versions.cancel.label', { version: version.id })}
            onclick={() => void installs.cancel()}
          >
            {t('install.cancel')}
          </Button>
        {:else}
          <Button
            aria-label={t(
              version.status === 'ready' ? 'versions.repair.label' : 'versions.download.label',
              { version: version.id },
            )}
            disabled={busy}
            onclick={() => void installs.start(version.id)}
          >
            {#if version.status === 'ready'}
              <Icon name="repair" />{t('versions.repair')}
            {:else}
              <Icon name="download" />{t(version.status === 'none' ? 'play.download' : 'play.resume')}
            {/if}
          </Button>
          {#if version.status !== 'none'}
            <Button
              aria-label={t('versions.remove.label', { version: version.id })}
              disabled={busy}
              onclick={() => void askToRemove(version.id)}
            >
              <Icon name="trash" />{t('versions.remove')}
            </Button>
          {/if}
        {/if}
      </div>
    </Row>
  {/each}
</Panel>

{#if removing}
  <Confirm
    title={t('versions.remove.title', { version: removing.version })}
    text={t('versions.remove.text', { size: size(removing.bytes), n: profiles })}
    action={t('versions.remove')}
    onconfirm={remove}
    onclose={() => (removing = null)}
  />
{/if}

<style>
  .actions {
    display: flex;
    flex: none;
    gap: 10px;
  }

  .actions :global(.version-progress) {
    width: 120px;
  }
</style>
