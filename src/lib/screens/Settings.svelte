<script lang="ts">
  import { app } from '../app.svelte';
  import { backup } from '../backup.svelte';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import JavaSettings from '../components/JavaSettings.svelte';
  import Languages from '../components/Languages.svelte';
  import Page from '../components/Page.svelte';
  import Panel from '../components/Panel.svelte';
  import Row from '../components/Row.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Slider from '../components/Slider.svelte';
  import Toggle from '../components/Toggle.svelte';
  import VersionList from '../components/VersionList.svelte';
  import { t } from '../i18n/index.svelte';
  import type { AfterLaunch } from '../ipc';

  const afterLaunch: AfterLaunch[] = ['hide', 'keep', 'close'];

  const { minGb, maxGb, automaticGb, manyModsGb, comfortableGb } = $derived(app.memory);
  const automatic = $derived(app.settings.memoryGb === null);
  const memoryGb = $derived(app.settings.memoryGb ?? automaticGb);
  const motionNote = $derived(
    app.reducedMotion ? 'system' : app.simpleEffects ? 'simple' : 'hint',
  );
</script>

<Page>
  <Panel title={t('settings.game')}>
    <Row tall>
      <div class="heading">
        <p>{t('settings.memory')}</p>
        <p>{t('settings.memory.value', { gb: memoryGb })}</p>
      </div>
      <!-- Ruszenie suwaka wyłącza przydział automatyczny. -->
      <Slider
        label={t('settings.memory')}
        text={t('settings.memory.value', { gb: memoryGb })}
        value={memoryGb}
        min={minGb}
        max={maxGb}
        oninput={(gb) => app.preview({ memoryGb: gb })}
        onchange={(gb) => void app.save({ memoryGb: gb })}
      />
      {#if memoryGb > comfortableGb}
        <p class="warning"><Icon name="alert" />{t('settings.memory.warning')}</p>
      {:else}
        <small>{t('settings.memory.range', { min: minGb, max: maxGb })}</small>
      {/if}
    </Row>
    <Row>
      <p>
        {t('settings.memory.automatic')}
        <small>
          {manyModsGb > automaticGb
            ? t('settings.memory.automatic.mods', { gb: automaticGb, many: manyModsGb })
            : t('settings.memory.automatic.hint', { gb: automaticGb })}
        </small>
      </p>
      <Toggle
        label={t('settings.memory.automatic')}
        checked={automatic}
        onchange={(on) => void app.save({ memoryGb: on ? null : automaticGb })}
      />
    </Row>
    <Row>
      <p>
        {t('settings.after')}
        <small>{t(`settings.after.${app.settings.afterLaunch}.hint`)}</small>
      </p>
      <Segmented
        label={t('settings.after')}
        value={app.settings.afterLaunch}
        options={afterLaunch.map((value) => ({ value, label: t(`settings.after.${value}`) }))}
        onchange={(value) => void app.save({ afterLaunch: value })}
      />
    </Row>
  </Panel>

  <VersionList />

  <Panel title={t('backup.title')}>
    <Row>
      <p>{t('backup.save')}<small>{backup.blocked ? t(`error.${backup.blocked}`) : t('backup.save.hint')}</small></p>
      <Button disabled={!backup.available} onclick={() => void backup.startSaving()}>
        <Icon name="download" />{t('backup.save.action')}
      </Button>
    </Row>
    <Row>
      <p>{t('backup.restore')}<small>{backup.blocked ? t(`error.${backup.blocked}`) : t('backup.restore.hint')}</small></p>
      <Button disabled={!backup.available} onclick={() => void backup.chooseFile()}>
        <Icon name="folder" />{t('backup.choose')}
      </Button>
    </Row>
  </Panel>

  <Panel title={t('settings.appearance')}>
    <Row>
      <p>{t('settings.language')}</p>
      <Languages />
    </Row>
    <Row>
      <p>
        {t('settings.animations')}
        <small>
          {t(`settings.animations.${motionNote}`)}
        </small>
      </p>
      <Toggle
        label={t('settings.animations')}
        checked={app.motion}
        disabled={app.reducedMotion}
        onchange={(animations) => void app.save({ animations })}
      />
    </Row>
  </Panel>

  <JavaSettings />

  <Panel title={t('settings.about')}>
    <Row>
      <p>
        Whispy Client {app.appVersion}
        <small>{t('settings.about.legal')}</small>
      </p>
    </Row>
  </Panel>
</Page>

<style>
  .heading {
    display: flex;
    justify-content: space-between;
  }

  .warning {
    display: flex;
    gap: 12px;
  }
</style>
