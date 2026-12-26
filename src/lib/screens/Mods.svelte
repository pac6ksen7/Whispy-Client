<script lang="ts">
  import { untrack } from 'svelte';

  import { app } from '../app.svelte';
  import BrowseMods from '../components/BrowseMods.svelte';
  import InstalledMods from '../components/InstalledMods.svelte';
  import Page from '../components/Page.svelte';
  import ProfilePicker from '../components/ProfilePicker.svelte';
  import Segmented from '../components/Segmented.svelte';
  import { t } from '../i18n/index.svelte';
  import { mods } from '../mods.svelte';

  const views = $derived([
    { value: 'installed' as const, label: t('mods.installed') },
    { value: 'browse' as const, label: t('mods.browse') },
  ]);
  const profile = $derived(app.profile?.id);
  const status = $derived(app.version?.status);

  // Po powrocie do okna też, bo pliki mogły się zmienić w menedżerze plików.
  $effect(() => {
    if (!profile || !app.focused) return;
    void status;
    untrack(() => void mods.load(profile));
  });

  $effect(() => {
    if (profile && status === 'ready') untrack(() => void mods.findUpdates(profile));
  });
</script>

<Page>
  <div class="top">
    <ProfilePicker down always />
    <Segmented
      label={t('mods.view')}
      value={mods.view}
      options={views}
      onchange={(view) => (mods.view = view)}
    />
  </div>
  {#if mods.view === 'installed'}<InstalledMods />{:else}<BrowseMods />{/if}
</Page>

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .top :global(.segmented) {
    margin-left: auto;
  }
</style>
