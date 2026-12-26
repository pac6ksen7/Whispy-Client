<script lang="ts">
  import { app } from '../app.svelte';
  import { backup, type Step } from '../backup.svelte';
  import { size, t } from '../i18n/index.svelte';
  import type { ProfileSize } from '../ipc';
  import Button from './Button.svelte';
  import Choices from './Choices.svelte';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';

  let { step }: { step: Extract<Step, { kind: 'choose' }> } = $props();

  const sizes = $derived(step.sizes);

  // Okno otwiera się od nowa przy każdym zapisie, więc wystarczą wartości początkowe.
  // svelte-ignore state_referenced_locally
  let chosen = $state(step.profiles);
  // svelte-ignore state_referenced_locally
  let worlds = $state(step.worlds);

  const items = $derived(
    sizes.flatMap(({ id, size: bytes, unreadable }) => {
      const profile = app.profiles.find((other) => other.id === id);
      if (!profile) return [];
      return [
        {
          key: id,
          title: `${app.profileName(profile)} · ${profile.version}`,
          note: unreadable ? t('backup.unreadable', { path: unreadable }) : size(bytes),
          disabled: unreadable !== null,
        },
      ];
    }),
  );
  const selected = $derived(sizes.filter(({ id }) => chosen.includes(id)));
  const sum = (part: (item: ProfileSize) => number) =>
    selected.reduce((total, item) => total + part(item), 0);
  const worldCount = $derived(sum((item) => item.worlds));
  const worldSize = $derived(sum((item) => item.worldsSize));
  const total = $derived(sum((item) => item.size) + (worlds ? worldSize : 0));
</script>

<Dialog title={t('backup.save.title')} error={backup.error} onclose={() => backup.close()}>
  {#if sizes.length > 0}
    <Choices {items} bind:chosen />
  {:else}
    <p>{t('backup.save.none')}</p>
  {/if}
  {#if worldSize > 0}
    <Choices
      items={[
        {
          key: 'worlds',
          title: t('backup.worlds'),
          // Po usuniętym świecie mogą zostać same kopie, które robi gra.
          note:
            worldCount > 0
              ? t('backup.worlds.note', { n: worldCount, size: size(worldSize) })
              : size(worldSize),
        },
      ]}
      bind:chosen={() => (worlds ? ['worlds'] : []), (next) => (worlds = next.length > 0)}
    />
  {/if}
  {#if sizes.length > 0}
    <p>{t('backup.save.text', { size: size(total) })}</p>
    <p class="note"><Icon name="alert" />{t('backup.accounts')}</p>
  {/if}
  {#snippet buttons(close)}
    <Button onclick={close}>{t('dialog.cancel')}</Button>
    <Button
      disabled={chosen.length === 0 || backup.waiting}
      onclick={() => void backup.save(chosen, worlds)}
    >
      {t('backup.save.action')}
    </Button>
  {/snippet}
</Dialog>

<style>
  .note {
    display: flex;
    gap: 12px;
  }
</style>
