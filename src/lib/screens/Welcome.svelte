<script lang="ts">
  import { app } from '../app.svelte';
  import { backup } from '../backup.svelte';
  import Cloud from '../cloud/Cloud.svelte';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import Languages from '../components/Languages.svelte';
  import { t } from '../i18n/index.svelte';
</script>

<!-- Pierwsze uruchomienie: język, start od zera albo kopia z innego komputera. -->
<div class="welcome">
  <Cloud />
  <h1>Whispy Client</h1>
  <Languages />
  <div class="actions">
    <Button disabled={!backup.available} onclick={() => void backup.chooseFile()}>
      <Icon name="repair" />{t('backup.restore')}
    </Button>
    <Button onclick={() => void app.finishFirstRun()}>{t('welcome.start')}</Button>
  </div>
  <p>{t('settings.about.legal')}</p>
</div>

<style>
  .welcome {
    height: 100%;
    padding: var(--bar-height) 48px 0;
    display: grid;
    align-content: center;
    justify-items: center;
    gap: 20px;
    text-align: center;
  }

  h1 {
    font-size: 27px;
    line-height: 36px;
  }

  .actions {
    display: flex;
    gap: 10px;
  }

  p {
    max-width: 760px;
    color: var(--text-soft);
  }
</style>
