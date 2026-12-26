<script lang="ts">
  import { backup } from '../backup.svelte';
  import { toAppError } from '../errors';
  import { size, t } from '../i18n/index.svelte';
  import { ipc } from '../ipc';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';
  import ProgressBar from './ProgressBar.svelte';
  import RestoreBackup from './RestoreBackup.svelte';
  import SaveBackup from './SaveBackup.svelte';

  const step = $derived(backup.step);
  const working = $derived(
    t(step?.kind === 'working' && step.saving ? 'backup.saving' : 'backup.restoring'),
  );
  const close = () => backup.close();

  /** We Flatpaku system podaje zastępczy adres pliku, z którego tylko nazwa coś mówi. */
  const shown = (path: string) => path.replace(/^\/run\/(user\/\d+|flatpak)\/doc\/.*\//, '');

  async function show(path: string) {
    try {
      await ipc.showBackup(path);
    } catch (error) {
      backup.error = toAppError(error);
    }
  }
</script>

{#snippet files(text: string, names: string[])}
  {#if names.length > 0}
    <p>{text}</p>
    <!-- WebKitGTK nie daje fokusu przewijanym listom, więc bez tego klawiatura ich nie przewinie. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <ul tabindex="0" aria-label={text}>
      <!-- Dwa profile mogą mieć plik o tej samej nazwie. -->
      {#each names as name, index (index)}<li>{name}</li>{/each}
    </ul>
  {/if}
{/snippet}

{#if step?.kind === 'choose'}
  <SaveBackup {step} />
{:else if step?.kind === 'preview'}
  <RestoreBackup {step} />
{:else if step?.kind === 'working'}
  <Dialog title={working} onescape={() => backup.cancel()} onclose={close}>
    <ProgressBar label={working} percent={backup.percent} />
    {#if !step.saving}<p>{t('backup.restoring.text')}</p>{/if}
    {#snippet buttons()}
      <Button disabled={backup.cancelling} onclick={() => backup.cancel()}>
        {t(backup.cancelling ? 'dialog.cancelling' : 'dialog.cancel')}
      </Button>
    {/snippet}
  </Dialog>
{:else if step?.kind === 'saved'}
  <Dialog title={t('backup.saved')} error={backup.error} onclose={close}>
    <p class="path">{shown(step.path)}</p>
    <p>{t('backup.saved.text', { size: size(step.saved.size) })}</p>
    <p>{t('backup.accounts')}</p>
    {@render files(
      t('backup.saved.skipped', { n: step.saved.skipped.length }),
      step.saved.skipped,
    )}
    {#snippet buttons(done)}
      <Button autofocus onclick={done}>{t('backup.done')}</Button>
      <Button onclick={() => void show(step.path)}>
        <Icon name="folder" />{t('backup.show')}
      </Button>
    {/snippet}
  </Dialog>
{:else if step?.kind === 'restored'}
  <Dialog title={t('backup.restored')} onclose={close}>
    <p>
      {#if step.result.profiles.length > 0}
        {t('backup.restored.text', { n: step.result.profiles.length })}
      {:else}
        {t('backup.restored.settings')}
      {/if}
    </p>
    {#if step.result.settingsFailed}<p>{t('backup.restored.settings.failed')}</p>{/if}
    {#if step.result.profiles.length > 0}<p>{t('backup.restored.accounts')}</p>{/if}
    {@render files(
      t('backup.restored.renamed', { n: step.result.renamed.length }),
      step.result.renamed,
    )}
    {@render files(
      t('backup.restored.skipped', { n: step.result.skipped.length }),
      step.result.skipped,
    )}
    {#if step.result.javaArgs}
      {@render files(t('backup.restored.java'), [step.result.javaArgs])}
    {/if}
    {#snippet buttons(done)}
      <Button autofocus onclick={done}>{t('backup.done')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .path {
    color: var(--text);
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }

  ul {
    margin: 0;
    padding: 12px;
    max-height: 108px;
    overflow-y: auto;
    list-style: none;
    border: 2px solid var(--line);
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
