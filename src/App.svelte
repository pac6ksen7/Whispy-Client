<script lang="ts">
  import { app } from './lib/app.svelte';
  import BackupDialogs from './lib/components/BackupDialogs.svelte';
  import CrashDialog from './lib/components/CrashDialog.svelte';
  import DropHint from './lib/components/DropHint.svelte';
  import RenderProbe from './lib/components/RenderProbe.svelte';
  import ShortageDialog from './lib/components/ShortageDialog.svelte';
  import TitleBar from './lib/components/TitleBar.svelte';
  import Toast from './lib/components/Toast.svelte';
  import { enter, leave } from './lib/motion';
  import Mods from './lib/screens/Mods.svelte';
  import Play from './lib/screens/Play.svelte';
  import Profiles from './lib/screens/Profiles.svelte';
  import Settings from './lib/screens/Settings.svelte';
  import Welcome from './lib/screens/Welcome.svelte';

  const screens = { play: Play, mods: Mods, profiles: Profiles, settings: Settings };
  const Screen = $derived(app.firstRun ? Welcome : screens[app.tab]);

  $effect(() => {
    document.documentElement.dataset.motion = app.motion ? 'on' : 'off';
  });
</script>

<div class={['window', { maximized: app.maximized }]}>
  <main>
    {#key Screen}
      <section
        class="screen"
        in:enter={{ x: 56 * app.direction }}
        out:leave={{ x: -40 * app.direction }}
      >
        <Screen />
      </section>
    {/key}
  </main>
  <TitleBar />
  <Toast />
  <DropHint />
  <CrashDialog />
  <ShortageDialog />
  <BackupDialogs />
  {#if app.needsProbe}<RenderProbe />{/if}
</div>

<style>
  .window {
    --bar-height: 50px;
    position: relative;
    isolation: isolate;
    height: 100%;
    overflow: hidden;
  }

  .window::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 50;
    border: 2px solid var(--line);
    pointer-events: none;
  }

  .maximized::after {
    display: none;
  }

  main {
    height: 100%;
    display: grid;
  }

  .screen {
    grid-area: 1 / 1;
    min-width: 0;
    min-height: 0;
  }
</style>
