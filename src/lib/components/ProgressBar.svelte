<script lang="ts">
  interface Props {
    label: string;
    percent: number;
    class?: string;
  }

  let { label, percent, class: className = '' }: Props = $props();
</script>

<div
  class={['bar', className]}
  role="progressbar"
  aria-label={label}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={percent}
>
  <span class="fill" style:transform={`scale3d(${percent / 100}, 1, 1)`}></span>
  <span class="text">{percent}%</span>
</div>

<style>
  .bar {
    position: relative;
    display: grid;
    place-items: center;
    height: 44px;
    border: 2px solid var(--text);
  }

  .fill {
    position: absolute;
    inset: 0;
    background: var(--line);
    transform-origin: 0 50%;
    transition: transform 180ms linear;
  }

  .text {
    position: relative;
  }
</style>
