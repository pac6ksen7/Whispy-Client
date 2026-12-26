<script lang="ts">
  import { app } from '../app.svelte';
  import { drawCloud } from './cloud';

  /** Znaki i tak przeskakują, więc 10 klatek na sekundę wystarcza. */
  const FRAME_MS = 100;
  const running = $derived(
    app.motion && !app.simpleEffects && app.focused && app.visible,
  );

  /** Czas ruchu chmury w sekundach. Stoi w miejscu, gdy okno jest nieaktywne. */
  let time = $state(0);

  $effect(() => {
    if (!running) return;
    const timer = setInterval(() => (time += FRAME_MS / 1000), FRAME_MS);
    return () => clearInterval(timer);
  });
</script>

<pre aria-hidden="true">{drawCloud(time)}</pre>

<style>
  /* Bez wyłączenia ligatur czcionka skleja sąsiednie znaki, na przykład „===”. */
  pre {
    margin: 0;
    font: inherit;
    font-variant-ligatures: none;
    font-feature-settings:
      'liga' 0,
      'calt' 0;
    line-height: 1;
    contain: strict;
    width: 50ch;
    height: 16em;
  }

  @media (min-width: 1600px) and (min-height: 940px) {
    pre {
      font-size: 27px;
    }
  }
</style>
