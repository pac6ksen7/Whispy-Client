<script lang="ts">
  import { app } from '../app.svelte';
  import { ipc } from '../ipc';

  /** Wzór dla `probe.rs`: lewa połowa czarna, prawa biała. Rust sprawdza, czy widać go w oknie. */
  function run(node: HTMLElement) {
    const start = async () => {
      const { x, y, width, height } = node.getBoundingClientRect();
      try {
        await ipc.probeRendering({ x, y, width, height });
      } catch (error) {
        app.fail(error);
      }
      app.needsProbe = false;
    };
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(start);
    });
    return () => cancelAnimationFrame(frame);
  }
</script>

<div aria-hidden="true" {@attach run}></div>

<style>
  div {
    position: fixed;
    z-index: 100;
    left: 16px;
    bottom: 16px;
    width: 64px;
    height: 32px;
    background: linear-gradient(90deg, #000 50%, #fff 50%);
  }
</style>
