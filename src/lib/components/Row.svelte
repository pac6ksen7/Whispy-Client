<script lang="ts">
  import type { Snippet } from 'svelte';

  /** Wiersz panelu. `tall` układa zawartość jedna pod drugą na pełną szerokość. */
  let { tall = false, children }: { tall?: boolean; children: Snippet } = $props();
</script>

<div class={['row', { tall }]}>{@render children()}</div>

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 68px;
    padding: 12px 18px;
  }

  .row + :global(.row) {
    border-top: 2px solid var(--line);
  }

  .tall {
    display: grid;
    align-items: stretch;
    justify-content: stretch;
    gap: 12px;
  }

  .row :global(small) {
    display: block;
    font-size: inherit;
    color: var(--text-soft);
  }
</style>
