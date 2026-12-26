<script lang="ts" generics="Value extends string">
  interface Props {
    label: string;
    value: Value;
    options: { value: Value; label: string }[];
    onchange: (value: Value) => void;
  }

  let { label, value, options, onchange }: Props = $props();

  const name = $props.id();
  const active = $derived(Math.max(0, options.findIndex((option) => option.value === value)));
</script>

<div class="segmented" role="radiogroup" aria-label={label} style:--count={options.length}>
  <span class="indicator" style:transform={`translate3d(${active * 100}%, 0, 0)`}></span>
  {#each options as option (option.value)}
    <label class={{ active: option.value === value }}>
      <input
        type="radio"
        {name}
        value={option.value}
        checked={option.value === value}
        onchange={() => onchange(option.value)}
      />
      {option.label}
    </label>
  {/each}
</div>

<style>
  .segmented {
    position: relative;
    flex: none;
    display: grid;
    grid-template-columns: repeat(var(--count), 1fr);
    border: 2px solid var(--border-off);
  }

  .indicator {
    position: absolute;
    inset: -2px auto -2px 0;
    width: calc(100% / var(--count));
    background: var(--raised);
    border: 2px solid var(--text);
    transition: transform var(--medium) var(--spring);
  }

  label {
    position: relative;
    display: grid;
    place-items: center;
    height: 40px;
    padding: 0 18px;
    color: var(--text-soft);
    white-space: nowrap;
  }

  label.active,
  label:hover {
    color: var(--text);
  }

  label:has(:focus-visible) {
    outline: 2px solid #ffffff;
    outline-offset: 2px;
  }

  input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
</style>
