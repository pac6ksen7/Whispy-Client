<script lang="ts">
  import { app } from '../app.svelte';
  import { t } from '../i18n/index.svelte';
  import Select from './Select.svelte';

  /** `always` pokazuje wybór profilu także wtedy, gdy wersja ma tylko jeden. */
  let { down = false, always = false }: { down?: boolean; always?: boolean } = $props();

  const versions = $derived(app.gameVersions.map(({ id }) => ({ value: id, label: id })));
  const profiles = $derived(
    app.versionProfiles.map((profile) => ({ value: profile.id, label: app.profileName(profile) })),
  );

  function choose(id: string) {
    const profile = app.profiles.find((profile) => profile.id === id);
    if (profile) void app.choose(profile);
  }
</script>

<Select
  {down}
  label={t('play.version')}
  value={app.settings.gameVersion}
  options={versions}
  onchange={(gameVersion) => void app.save({ gameVersion })}
/>
{#if app.profile && (always || profiles.length > 1)}
  <Select
    {down}
    label={t('play.profile')}
    value={app.profile.id}
    options={profiles}
    onchange={choose}
  />
{/if}
