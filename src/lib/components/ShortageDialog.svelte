<script lang="ts">
  import { game } from '../game.svelte';
  import { number, t } from '../i18n/index.svelte';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';

  const memory = $derived(game.shortage?.memory);

  /** Najpierw zamknięcie okna, bo po starcie gry launcher może zniknąć. */
  function play(close: () => void) {
    const profile = game.shortage?.profile;
    close();
    if (profile) void game.play(profile, true);
  }
</script>

{#if memory}
  <Dialog title={t('shortage.title')} onclose={() => void game.closeShortage()}>
    <p>{t('shortage.text', { gb: memory.gb, free: number(memory.freeGb) })}</p>
    <p>{t('shortage.advice')}</p>
    {#snippet buttons(close)}
      <Button onclick={close}>{t('dialog.cancel')}</Button>
      <Button onclick={() => play(close)}>{t('shortage.play')}</Button>
    {/snippet}
  </Dialog>
{/if}
