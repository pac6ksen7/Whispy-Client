<script lang="ts" generics="Value extends string">
  import { enter, leave } from '../motion';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  interface Props {
    label: string;
    value: Value;
    options: { value: Value; label: string }[];
    /** Lista otwiera się w dół. Bez tego w górę. */
    down?: boolean;
    onchange: (value: Value) => void;
  }

  let { label, value, options, down = false, onchange }: Props = $props();

  const id = $props.id();
  let open = $state(false);
  let highlighted = $state(0);
  let root = $state<HTMLElement>();
  const current = $derived(options.find((option) => option.value === value));
  /** Dłuższa nazwa jest na przycisku ucięta. Czcionka ma stałą szerokość. */
  const isCut = $derived((current?.label.length ?? 0) > 12);

  function show() {
    highlighted = Math.max(0, options.findIndex((option) => option.value === value));
    open = true;
  }

  function choose(index: number) {
    const option = options[index];
    open = false;
    if (option && option.value !== value) onchange(option.value);
  }

  function onkeydown(event: KeyboardEvent) {
    const { key } = event;
    if (!open) {
      if (key === 'ArrowDown' || key === 'ArrowUp') {
        event.preventDefault();
        show();
      }
      return;
    }
    if (key === 'Escape' || key === 'Tab') {
      // Escape zamyka tylko listę, a nie okno, w którym ona jest.
      if (key === 'Escape') event.preventDefault();
      open = false;
    } else if (key === 'Enter' || key === ' ') {
      event.preventDefault();
      choose(highlighted);
    } else if (key === 'ArrowDown' || key === 'ArrowUp') {
      event.preventDefault();
      const step = key === 'ArrowDown' ? 1 : -1;
      highlighted = (highlighted + step + options.length) % options.length;
    }
  }

  function closeOutside(event: PointerEvent) {
    if (open && !root?.contains(event.target as Node)) open = false;
  }
</script>

<svelte:window onpointerdown={closeOutside} onblur={() => (open = false)} />

<div class="select" bind:this={root}>
  {#if open}
    <ul
      class={['menu', { down }]}
      role="listbox"
      id="{id}-list"
      aria-label={label}
      in:enter={{ y: down ? -12 : 12 }}
      out:leave={{ y: down ? -8 : 8 }}
      {@attach (menu) => {
        const item = menu.children[highlighted];
        item?.scrollIntoView({ block: 'nearest' });
      }}
    >
      {#each options as option, index (option.value)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="{id}-{index}"
          role="option"
          aria-selected={option.value === value}
          class={{ highlighted: index === highlighted }}
          onpointerenter={() => (highlighted = index)}
          onclick={() => choose(index)}
        >
          <span>{option.label}</span>
          {#if option.value === value}<Icon name="check" />{/if}
        </li>
      {/each}
    </ul>
  {/if}

  <Button
    class="trigger"
    role="combobox"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls="{id}-list"
    aria-activedescendant={open ? `${id}-${highlighted}` : undefined}
    aria-label={label}
    title={isCut && !open ? current?.label : undefined}
    onclick={() => (open ? (open = false) : show())}
    {onkeydown}
  >
    <span class="text">
      <small>{label}</small>
      <span>{current?.label ?? value}</span>
    </span>
    <span class={['arrow', { open }]}><Icon name="down" /></span>
  </Button>
</div>

<style>
  .select {
    position: relative;
  }

  .select :global(.trigger) {
    justify-content: space-between;
    width: 212px;
    height: 56px;
    padding: 0 14px 0 16px;
    gap: 6px;
    text-align: left;
    white-space: nowrap;
  }

  .text {
    display: grid;
    min-width: 0;
  }

  .text > *,
  li span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    font-size: inherit;
    color: var(--text-soft);
  }

  .arrow {
    transition: transform var(--medium) var(--spring);
  }

  .arrow.open {
    transform: scaleY(-1);
  }

  .menu {
    position: absolute;
    z-index: 5;
    inset: auto auto calc(100% + 6px) 0;
    min-width: 100%;
    width: max-content;
    max-height: 324px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    background: var(--bg);
    border: 2px solid var(--text);
  }

  .menu.down {
    inset: calc(100% + 6px) auto auto 0;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 40px;
    padding: 0 14px 0 18px;
  }

  li.highlighted {
    background: var(--raised);
  }
</style>
