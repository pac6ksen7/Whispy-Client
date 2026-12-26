<script lang="ts">
  interface Props {
    label: string;
    value: number;
    /** Wartość odczytywana na głos, na przykład „4 GB”. */
    text: string;
    min: number;
    max: number;
    /** Wywoływane w trakcie przeciągania. */
    oninput: (value: number) => void;
    /** Wywoływane po puszczeniu suwaka. */
    onchange: (value: number) => void;
  }

  let { label, value, text, min, max, oninput, onchange }: Props = $props();

  const fill = $derived(max > min ? (value - min) / (max - min) : 1);
</script>

<input
  type="range"
  aria-label={label}
  aria-valuetext={text}
  {min}
  {max}
  step="1"
  {value}
  style:--fill={fill}
  oninput={(event) => oninput(event.currentTarget.valueAsNumber)}
  onchange={(event) => onchange(event.currentTarget.valueAsNumber)}
/>

<style>
  input {
    --thumb: 16px;
    appearance: none;
    -webkit-appearance: none;
    display: block;
    width: 100%;
    height: 32px;
    margin: 0;
    background: none;
  }

  input::-webkit-slider-runnable-track {
    --edge: calc(var(--thumb) / 2 + (100% - var(--thumb)) * var(--fill));
    height: 16px;
    border: 2px solid var(--text);
    background: linear-gradient(90deg, #8a8a8a var(--edge), var(--bg) var(--edge));
  }

  input::-webkit-slider-thumb {
    appearance: none;
    -webkit-appearance: none;
    width: var(--thumb);
    height: 32px;
    margin-top: -10px;
    background: var(--text);
    border: 2px solid var(--bg);
  }
</style>
