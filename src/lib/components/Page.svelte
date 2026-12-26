<script lang="ts">
  import type { Snippet } from 'svelte';

  let { children }: { children: Snippet } = $props();
</script>

<div class="scroll">
  <div class="column">{@render children()}</div>
</div>

<style>
  .scroll {
    height: 100%;
    padding: calc(var(--bar-height) + 20px) 24px 24px;
    overflow-y: auto;
    scrollbar-gutter: stable both-edges;
  }

  .column {
    max-width: 860px;
    margin: 0 auto;
    display: grid;
    gap: 20px;
  }
</style>
