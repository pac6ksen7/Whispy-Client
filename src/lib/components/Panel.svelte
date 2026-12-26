<script lang="ts">
  import type { Snippet } from 'svelte';

  /** `note` to krótki dopisek po prawej stronie nagłówka. */
  interface Props {
    title: string;
    note?: string;
    /** Przycisk w nagłówku. */
    action?: Snippet;
    children: Snippet;
  }

  let { title, note = '', action, children }: Props = $props();

  const id = $props.id();
</script>

<section aria-labelledby={id}>
  <h2>
    <span {id}>{title}</span>
    {note}
    {@render action?.()}
  </h2>
  {@render children()}
</section>

<style>
  section {
    border: 2px solid var(--line);
  }

  h2 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 48px;
    padding: 0 18px;
    background: var(--line);
  }
  h2 span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h2 :global(.button) {
    height: 36px;
    margin: 6px -12px 6px 0;
    background: var(--line);
  }

  /* Na szarym tle przygaszony napis byłby nieczytelny. */
  h2 :global(.button:disabled) {
    background: var(--bg);
  }
</style>
