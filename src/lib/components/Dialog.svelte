<script lang="ts">
  import type { Snippet } from 'svelte';

  import { errorText } from '../errors';
  import type { AppError } from '../ipc';
  import { enter } from '../motion';
  import Icon from './Icon.svelte';

  interface Props {
    title: string;
    /** Błąd widać w samym oknie, bo wszystko pod nim jest nieaktywne. */
    error?: AppError | null;
    children: Snippet;
    /** Pierwszy element, który przyjmuje fokus, dostaje go po otwarciu. */
    buttons: Snippet<[close: () => void]>;
    /** Podany mówi, co robi Escape zamiast zamknięcia okna. */
    onescape?: () => void;
    onclose: () => void;
  }

  let { title, error = null, children, buttons, onescape, onclose }: Props = $props();

  const id = $props.id();
  let dialog = $state<HTMLDialogElement>();

  /** Przeglądarka oddaje wtedy fokus elementowi, który otworzył okno. */
  const close = () => dialog?.close();

  /**
   * Samo `cancel` nie wystarczy, bo w WebView2 drugi Escape z rzędu zamyka okno mimo wszystko.
   * Zdarzenie jest na całym oknie, bo wyłączony przycisk oddaje fokus stronie.
   */
  function onkeydown(event: KeyboardEvent) {
    if (!onescape || event.key !== 'Escape') return;
    event.preventDefault();
    if (!event.repeat) onescape();
  }
</script>

<svelte:window {onkeydown} />

<dialog
  bind:this={dialog}
  aria-labelledby="{id}-title"
  aria-describedby="{id}-content"
  data-tauri-drag-region
  {onclose}
  oncancel={(event) => {
    if (onescape) event.preventDefault();
  }}
  {@attach (element) => element.showModal()}
>
  <div class="box" in:enter|global={{ y: 20 }}>
    <h2 id="{id}-title">{title}</h2>
    <div class="content" id="{id}-content">{@render children()}</div>
    {#if error}
      <div class="error" role="alert">
        <Icon name="alert" />
        <p>
          {errorText(error)}
          {#if error.detail}<small>{error.detail}</small>{/if}
        </p>
      </div>
    {/if}
    <div class="buttons">{@render buttons(close)}</div>
  </div>
</dialog>

<style>
  dialog {
    padding: 0;
    border: 0;
    color: inherit;
    background: none;
    overflow: visible;
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.72);
  }

  .box {
    width: min(560px, 100vw - 48px);
    max-height: calc(100vh - 24px);
    overflow-y: auto;
    padding: 24px;
    display: grid;
    gap: 16px;
    background: var(--bg);
    border: 2px solid var(--text);
  }

  h2 {
    overflow-wrap: anywhere;
  }

  .content {
    display: grid;
    gap: 16px;
    color: var(--text-soft);
  }

  /* Lista wyboru wychodzi poza okno, zamiast dodawać mu pasek przewijania. */
  .box:has(:global([role='listbox'])) {
    overflow: visible;
  }

  .error {
    display: flex;
    gap: 12px;
  }

  .error p {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  small {
    display: block;
    font-size: inherit;
    color: var(--text-soft);
    user-select: text;
    -webkit-user-select: text;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 8px;
  }
</style>
