<script lang="ts">
  import { app } from '../app.svelte';
  import { t, type Language } from '../i18n/index.svelte';
  import Segmented from './Segmented.svelte';

  const languages: { value: Language; label: string }[] = [
    { value: 'en', label: 'English' },
    { value: 'pl', label: 'Polski' },
  ];

  function change(language: Language) {
    // Ekran powitalny zapisuje ustawienia dopiero na końcu.
    if (app.firstRun) app.preview({ language });
    else void app.save({ language });
  }
</script>

<Segmented
  label={t('settings.language')}
  value={app.settings.language}
  options={languages}
  onchange={change}
/>
