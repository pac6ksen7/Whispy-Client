<script lang="ts">
  import { app } from '../app.svelte';
  import { toAppError } from '../errors';
  import { t } from '../i18n/index.svelte';
  import type { AppError } from '../ipc';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import Select from './Select.svelte';
  import TextField from './TextField.svelte';

  interface Props {
    title: string;
    text?: string;
    name?: string;
    /** Podana pokazuje też wybór wersji gry. */
    version?: string;
    action: string;
    onsubmit: (name: string, version: string) => Promise<void>;
    onclose: () => void;
  }

  let { title, text, name = '', version, action, onsubmit, onclose }: Props = $props();

  const LONGEST = 40;
  const id = $props.id();
  // Okno otwiera się od nowa dla każdego profilu, więc wystarczą wartości początkowe.
  // svelte-ignore state_referenced_locally
  let value = $state(name);
  // svelte-ignore state_referenced_locally
  let chosen = $state(version ?? '');
  let working = $state(false);
  let error = $state.raw<AppError | null>(null);
  const versions = $derived(app.gameVersions.map(({ id }) => ({ value: id, label: id })));

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const dialog = (event.currentTarget as HTMLElement).closest('dialog');
    working = true;
    error = null;
    try {
      await onsubmit(value, chosen);
      dialog?.close();
    } catch (reason) {
      // Okno można zamknąć, zanim skończy się duplikowanie.
      if (dialog?.open) error = toAppError(reason);
      else app.fail(reason);
    }
    working = false;
  }
</script>

<Dialog {title} {error} {onclose}>
  <form {id} onsubmit={(event) => void submit(event)}>
    {#if text}<p>{text}</p>{/if}
    <div class="fields">
      <TextField label={t('profiles.name')} maxlength={LONGEST} bind:value />
      {#if version}
        <Select
          down
          label={t('play.version')}
          value={chosen}
          options={versions}
          onchange={(next) => (chosen = next)}
        />
      {/if}
    </div>
  </form>
  {#snippet buttons(close)}
    <Button onclick={close}>{t(working ? 'dialog.close' : 'dialog.cancel')}</Button>
    <Button type="submit" form={id} disabled={working || value.trim() === ''}>
      {working ? t('dialog.working') : action}
    </Button>
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 16px;
  }

  .fields {
    display: flex;
    gap: 10px;
    color: var(--text);
  }
</style>
