<script lang="ts" module>
  import alert from 'pixelarticons/svg/square-alert-sharp.svg?raw';
  import check from 'pixelarticons/svg/check.svg?raw';
  import close from 'pixelarticons/svg/close.svg?raw';
  import copy from 'pixelarticons/svg/copy-sharp.svg?raw';
  import download from 'pixelarticons/svg/download-sharp.svg?raw';
  import down from 'pixelarticons/svg/chevron-down.svg?raw';
  import edit from 'pixelarticons/svg/pen-square-sharp.svg?raw';
  import folder from 'pixelarticons/svg/folder-sharp.svg?raw';
  import maximize from 'pixelarticons/svg/square-sharp.svg?raw';
  import minimize from 'pixelarticons/svg/minus.svg?raw';
  import mods from 'pixelarticons/svg/package.svg?raw';
  import plus from 'pixelarticons/svg/plus.svg?raw';
  import profiles from 'pixelarticons/svg/grid-2x2-2-sharp.svg?raw';
  import repair from 'pixelarticons/svg/reload-sharp.svg?raw';
  import trash from 'pixelarticons/svg/trash-sharp.svg?raw';

  const icons = {
    alert,
    check,
    close,
    copy,
    down,
    download,
    edit,
    folder,
    maximize,
    minimize,
    mods,
    plus,
    profiles,
    repair,
    trash,
  };
  export type IconName = keyof typeof icons;
</script>

<script lang="ts">
  /** Siatka ikon ma 24 px, więc ostre są wielokrotności 24 oraz 12. */
  let { name, size = 24 }: { name: IconName; size?: number } = $props();
</script>

<span style:width={`${size}px`} style:height={`${size}px`} aria-hidden="true">
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- pliki SVG z pakietu, nie dane z sieci -->
  {@html icons[name]}
</span>

<style>
  span {
    display: block;
    flex: none;
  }

  span :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
    shape-rendering: crispEdges;
  }
</style>
