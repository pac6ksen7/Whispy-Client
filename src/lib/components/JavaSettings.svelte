<script lang="ts">
  import { app } from '../app.svelte';
  import { errorText, toAppError } from '../errors';
  import { t } from '../i18n/index.svelte';
  import { ipc, type AppError, type Collector } from '../ipc';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';
  import Panel from './Panel.svelte';
  import Row from './Row.svelte';
  import Segmented from './Segmented.svelte';
  import TextField from './TextField.svelte';

  const collectors: Collector[] = ['auto', 'g1', 'zgc'];

  /** Błędny tekst zostaje w polu do poprawienia, a w ustawieniach jest nadal poprzedni. */
  let args = $derived(app.settings.javaArgs);
  let error = $state.raw<AppError | null>(null);

  async function save() {
    const text = args.trim();
    error = null;
    try {
      await ipc.checkJavaArgs(text);
      await app.save({ javaArgs: text });
    } catch (reason) {
      error = toAppError(reason);
    }
  }

  async function openFolder() {
    try {
      await ipc.openDataFolder();
    } catch (reason) {
      app.fail(reason);
    }
  }
</script>

<Panel title={t('settings.advanced')}>
  <Row tall>
    <p>
      {t('settings.collector')}
      <small>{t(`settings.collector.${app.settings.collector}.hint`)}</small>
    </p>
    <Segmented
      label={t('settings.collector')}
      value={app.settings.collector}
      options={collectors.map((value) => ({ value, label: t(`settings.collector.${value}`) }))}
      onchange={(collector) => void app.save({ collector })}
    />
  </Row>
  <Row tall>
    <TextField
      label={t('settings.java')}
      bind:value={args}
      aria-invalid={error !== null}
      aria-describedby="java-note"
      onchange={() => void save()}
    />
    {#if error}
      <p class="error" id="java-note" role="alert"><Icon name="alert" />{errorText(error)}</p>
    {:else}
      <small id="java-note">{t('settings.java.hint')}</small>
    {/if}
  </Row>
  <Row>
    <p class="folder">{t('settings.folder')}<small>{app.dataFolder}</small></p>
    <Button onclick={() => void openFolder()}>
      <Icon name="folder" />{t('settings.folder.open')}
    </Button>
  </Row>
</Panel>

<style>
  .error {
    display: flex;
    gap: 12px;
  }

  .folder {
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
