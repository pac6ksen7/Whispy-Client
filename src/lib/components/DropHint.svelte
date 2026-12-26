<script lang="ts">
  import { app } from '../app.svelte';
  import { drop } from '../drop.svelte';
  import { t } from '../i18n/index.svelte';
  import { enter, leave } from '../motion';
  import Icon from './Icon.svelte';

  // Zostaje też na czas znikania, gdy nad oknem nie ma już pliku.
  const text = $derived(
    drop.active === 'backup'
      ? t('backup.drop')
      : t('mods.drop', { profile: app.profile ? app.profileName(app.profile) : '' }),
  );
</script>

{#if drop.active}
  <div in:enter={{ scale: 0.98 }} out:leave>
    <Icon name={drop.active === 'backup' ? 'repair' : 'mods'} size={72} />
    <p>{text}</p>
  </div>
{/if}

<style>
  div {
    position: absolute;
    z-index: 40;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 20px;
    padding: 48px;
    text-align: center;
    background: rgb(0 0 0 / 0.88);
    border: 2px solid var(--text);
    pointer-events: none;
  }
</style>
