<script lang="ts">
  import { app, TABS } from '../app.svelte';
  import { t } from '../i18n/index.svelte';

  const active = $derived(TABS.indexOf(app.tab));

  function onkeydown(event: KeyboardEvent) {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    const next = TABS[active + step];
    if (step === 0 || !next) return;
    event.preventDefault();
    app.open(next);
    const list = event.currentTarget as HTMLElement;
    list.querySelectorAll<HTMLElement>('[role=tab]')[active]?.focus();
  }
</script>

<div class="tabs" role="tablist" tabindex="-1" aria-label={t('tab.label')} {onkeydown}>
  <span class="indicator" style:transform={`translate3d(${active * 100}%, 0, 0)`}></span>
  {#each TABS as tab (tab)}
    <button
      role="tab"
      aria-selected={tab === app.tab}
      tabindex={tab === app.tab ? 0 : -1}
      onclick={() => app.open(tab)}
    >
      {t(`tab.${tab}`)}
    </button>
  {/each}
</div>

<style>
  .tabs {
    position: relative;
    display: grid;
    grid-template-columns: repeat(4, 144px);
  }

  .indicator {
    position: absolute;
    inset: 0 auto -2px 0;
    width: 25%;
    background: var(--raised);
    box-shadow: inset 0 -4px 0 var(--text);
    transition: transform var(--medium) var(--spring);
  }

  button {
    position: relative;
    color: var(--text-soft);
  }

  button:hover,
  button[aria-selected='true'] {
    color: var(--text);
  }

  button:focus-visible {
    outline-offset: -6px;
  }
</style>
