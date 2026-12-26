<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { ModEntry } from '../ipc';
  import { mods } from '../mods.svelte';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';
  import ModIcon from './ModIcon.svelte';
  import Row from './Row.svelte';
  import Toggle from './Toggle.svelte';

  interface Props {
    mod: ModEntry;
    onenable: (enabled: boolean) => void;
    /** Brak oznacza mod podstawowy, którego nie da się usunąć z profilu. */
    onremove?: () => void;
  }

  let { mod, onenable, onremove }: Props = $props();

  const working = $derived(mods.working.includes(mod.file));
</script>

<Row>
  <div class={['mod', { off: !mod.enabled }]}>
    {#if onremove}<ModIcon url={mod.iconUrl} />{/if}
    <div class="text">
      <p>{mod.title} <span>{mod.version}</span></p>
      {#each mod.issues as issue (issue.kind + issue.other)}
        <p class="issue">
          <Icon name="alert" />{t(`mods.issue.${issue.kind}`, { other: issue.other })}
        </p>
      {/each}
    </div>
  </div>
  <div class="actions">
    {#if mods.updates.includes(mod.file)}
      <Button
        aria-label={t('mods.update.label', { title: mod.title })}
        disabled={working}
        onclick={() => void mods.update([mod.file])}
      >
        {t(mods.updating.includes(mod.file) ? 'mods.updating' : 'mods.update')}
      </Button>
    {/if}
    <Toggle
      label={t('mods.enable', { title: mod.title })}
      checked={mod.enabled}
      disabled={working}
      onchange={onenable}
    />
    {#if onremove}
      <Button
        class="icon"
        aria-label={t('mods.remove', { title: mod.title })}
        title={t('mods.remove', { title: mod.title })}
        disabled={working}
        onclick={onremove}
      >
        <Icon name="trash" />
      </Button>
    {/if}
  </div>
</Row>

<style>
  .mod {
    display: flex;
    align-items: center;
    gap: 16px;
    min-width: 0;
  }

  .text {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  span {
    color: var(--text-soft);
  }

  .off p {
    color: var(--text-off);
  }

  .issue {
    display: flex;
    gap: 10px;
  }

  .actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
  }
</style>
