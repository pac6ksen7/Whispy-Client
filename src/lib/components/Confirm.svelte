<script lang="ts">
  import { app } from '../app.svelte';
  import { toAppError } from '../errors';
  import { t } from '../i18n/index.svelte';
  import type { AppError } from '../ipc';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';

  interface Props {
    title: string;
    text: string;
    /** Dodatkowe wiersze, których launcher nie tłumaczy. */
    details?: string[];
    /** Napis na przycisku, który wykonuje akcję. */
    action: string;
    cancel?: string;
    /** Akcja nie zamyka okna. */
    stay?: boolean;
    onconfirm: () => void | Promise<void>;
    onclose: () => void;
  }

  let {
    title,
    text,
    details = [],
    action,
    cancel = t('dialog.cancel'),
    stay = false,
    onconfirm,
    onclose,
  }: Props = $props();

  let working = $state(false);
  let closed = false;
  let error = $state.raw<AppError | null>(null);

  async function confirm(close: () => void) {
    working = true;
    error = null;
    try {
      await onconfirm();
      if (!stay) close();
    } catch (reason) {
      if (closed) app.fail(reason);
      else error = toAppError(reason);
    }
    working = false;
  }
</script>

<Dialog
  {title}
  {error}
  onclose={() => {
    closed = true;
    onclose();
  }}
>
  <p>{text}</p>
  {#if details.length > 0}
    <ul>
      {#each details as detail, index (index)}<li>{detail}</li>{/each}
    </ul>
  {/if}
  {#snippet buttons(close)}
    <!-- Pierwszy przycisk dostaje fokus, więc Enter niczego nie usunie. -->
    <Button onclick={close}>{working ? t('dialog.close') : cancel}</Button>
    <Button disabled={working} onclick={() => void confirm(close)}>
      {working ? t('dialog.working') : action}
    </Button>
  {/snippet}
</Dialog>

<style>
  ul {
    margin: 0;
    padding: 12px;
    list-style: none;
    color: var(--text);
    border: 2px solid var(--line);
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
