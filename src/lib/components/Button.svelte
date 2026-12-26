<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = Omit<HTMLButtonAttributes, 'class'> & { class?: string; children: Snippet };

  let { class: className = '', children, ...rest }: Props = $props();
</script>

<button type="button" {...rest} class={['button', className]}>
  {@render children()}
</button>

<style>
  .button {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    height: 44px;
    padding: 0 20px;
    background: var(--bg);
    border: 2px solid var(--text);
    transition: transform 70ms var(--ease);
  }

  .button.icon {
    width: 44px;
    padding: 0;
  }

  /* Rozjaśnienie pod kursorem. */
  .button::before {
    content: '';
    position: absolute;
    z-index: -1;
    inset: 0;
    background: #ffffff;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }

  .button:not(:disabled):hover::before {
    opacity: 0.14;
  }

  .button:not(:disabled):active {
    transform: scale(0.98);
  }

  .button:not(:disabled):active::before {
    opacity: 0.26;
  }

  .button:disabled {
    color: var(--text-off);
    border-color: var(--border-off);
  }
</style>
