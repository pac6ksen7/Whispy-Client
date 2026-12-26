<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'class' | 'value'> & { label: string; value: string };

  let { label, value = $bindable(), ...rest }: Props = $props();
</script>

<label>
  <small>{label}</small>
  <input type="text" autocomplete="off" spellcheck="false" {...rest} bind:value />
</label>

<style>
  label {
    flex: 1;
    min-width: 0;
    display: grid;
    height: 56px;
    padding: 2px 16px;
    border: 2px solid var(--text);
  }

  label:has(:focus-visible) {
    outline: 2px solid #ffffff;
    outline-offset: 2px;
  }

  small {
    font-size: inherit;
    color: var(--text-soft);
    white-space: nowrap;
    overflow: hidden;
  }

  input {
    width: 100%;
    padding: 0;
    border: 0;
    outline: 0;
    background: none;
    user-select: text;
    -webkit-user-select: text;
  }

  input::selection {
    color: var(--bg);
    background: var(--text);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }
</style>
