<script lang="ts">
  import { app } from '../app.svelte';
  import { backup, type Step } from '../backup.svelte';
  import { date, size, t } from '../i18n/index.svelte';
  import Button from './Button.svelte';
  import Choices from './Choices.svelte';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';

  let { step }: { step: Extract<Step, { kind: 'preview' }> } = $props();

  const preview = $derived(step.backup);

  // svelte-ignore state_referenced_locally
  let chosen = $state(step.profiles);
  // svelte-ignore state_referenced_locally
  let settings = $state(step.settings);

  const items = $derived(
    preview.profiles.map(({ index, name, version, supported, mods, worlds, size: bytes }) => ({
      key: index,
      title: `${name || t('profiles.default')} · ${version}`,
      note: supported
        ? [
            t('mods.base.count', { n: mods }),
            t('backup.worlds.count', { n: worlds }),
            size(bytes),
          ].join(' · ')
        : t('backup.unsupported'),
      disabled: !supported,
    })),
  );
  const missing = $derived(
    app.gameVersions
      .filter(({ id, status }) => {
        const needed = preview.profiles.some((p) => p.version === id && chosen.includes(p.index));
        return needed && status !== 'ready';
      })
      .map(({ id }) => id),
  );
</script>

<Dialog title={t('backup.restore.title')} error={backup.error} onclose={() => backup.close()}>
  <p>
    {t('backup.restore.date', { date: date(preview.created) })}
    <!-- Przy pierwszym uruchomieniu nie ma jeszcze żadnych profili. -->
    {#if !app.firstRun}{t('backup.restore.text')}{/if}
  </p>
  <Choices {items} bind:chosen />
  {#if preview.settings}
    <Choices
      items={[
        { key: 'settings', title: t('backup.settings'), note: t('backup.settings.note') },
      ]}
      bind:chosen={() => (settings ? ['settings'] : []), (next) => (settings = next.length > 0)}
    />
  {/if}
  {#if missing.length > 0}
    <p>{t('backup.restore.versions', { versions: missing.join(', ') })}</p>
  {/if}
  <p class="note"><Icon name="alert" />{t('backup.trust')}</p>
  {#snippet buttons(close)}
    <Button onclick={close}>{t('dialog.cancel')}</Button>
    <Button
      disabled={chosen.length === 0 && !settings}
      onclick={() => void backup.restore(preview, chosen, settings)}
    >
      <Icon name="repair" />{t('backup.restore.action')}
    </Button>
  {/snippet}
</Dialog>

<style>
  .note {
    display: flex;
    gap: 12px;
  }
</style>
