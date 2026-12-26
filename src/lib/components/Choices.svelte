<script lang="ts" generics="Key extends string | number">
  import Toggle from './Toggle.svelte';

  interface Props {
    items: { key: Key; title: string; note: string; disabled?: boolean }[];
    chosen: Key[];
  }

  let { items, chosen = $bindable() }: Props = $props();

  function change(key: Key, on: boolean) {
    chosen = on ? [...chosen, key] : chosen.filter((other) => other !== key);
  }
</script>

<ul>
  {#each items as { key, title, note, disabled } (key)}
    <li>
      <p>{title}<small>{note}</small></p>
      <Toggle
        label={title}
        checked={chosen.includes(key)}
        {disabled}
        onchange={(on) => change(key, on)}
      />
    </li>
  {/each}
</ul>

<style>
  ul {
    margin: 0;
    padding: 0;
    /* Całe okno ma się zmieścić także przy najmniejszej wysokości programu. */
    max-height: clamp(120px, 100vh - 490px, 232px);
    overflow-y: auto;
    list-style: none;
    border: 2px solid var(--line);
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 60px;
    padding: 6px 12px;
  }

  li + li {
    border-top: 2px solid var(--line);
  }

  p {
    min-width: 0;
    color: var(--text);
    overflow-wrap: anywhere;
  }

  small {
    display: block;
    font-size: inherit;
    color: var(--text-soft);
  }
</style>
