<script lang="ts">
  import Icon from './Icon.svelte';

  interface Props {
    label: string;
    checked: boolean;
    disabled?: boolean;
    onchange: (checked: boolean) => void;
  }

  let { label, checked, disabled = false, onchange }: Props = $props();
</script>

<button
  type="button"
  role="switch"
  class={['toggle', { on: checked }]}
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => onchange(!checked)}
>
  <span class="mark"><Icon name="check" /></span>
  <span class="knob"></span>
</button>

<style>
  .toggle {
    position: relative;
    flex: none;
    width: 76px;
    height: 40px;
    border: 2px solid var(--border-off);
  }

  .mark {
    position: absolute;
    top: 6px;
    left: 8px;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }

  .toggle.on {
    border-color: var(--text);
  }

  .on .mark {
    opacity: 1;
  }

  .knob {
    position: absolute;
    inset: 4px auto 4px 4px;
    width: 28px;
    background: var(--border-off);
    transition: transform var(--medium) var(--spring);
  }

  .on .knob {
    background: var(--text);
    transform: translate3d(36px, 0, 0);
  }

  .toggle:disabled {
    opacity: 0.55;
  }
</style>
