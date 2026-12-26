<script lang="ts">
  import { app } from '../app.svelte';
  import { t } from '../i18n/index.svelte';
  import { ACCOUNTS, type ModEntry } from '../ipc';
  import { mods } from '../mods.svelte';
  import Button from './Button.svelte';
  import Confirm from './Confirm.svelte';
  import Icon from './Icon.svelte';
  import ModRow from './ModRow.svelte';
  import Panel from './Panel.svelte';
  import Row from './Row.svelte';

  let removing = $state.raw<ModEntry | null>(null);
  /** Mod z kontami, o którego wyłączenie trzeba dopytać. */
  let accounts = $state.raw<ModEntry | null>(null);

  const own = $derived(mods.list?.mods ?? []);
  const base = $derived(mods.list?.base ?? []);
  const missing = $derived(app.version?.missingMods ?? []);
  const version = $derived(app.settings.gameVersion);
  const updating = $derived(mods.updating.length > 0);

  const count = (n: number) => (n > 0 ? t('mods.base.count', { n }) : '');

  function enableBase(mod: ModEntry, enabled: boolean) {
    if (mod.projectId === ACCOUNTS && !enabled) accounts = mod;
    else void mods.enableBase(mod, enabled);
  }

  function remove() {
    if (removing) void mods.remove(removing);
  }

  function disableAccounts() {
    if (accounts) void mods.enableBase(accounts, false);
  }
</script>

{#snippet updateAll()}
  <Button disabled={updating} onclick={() => void mods.update(mods.updates)}>
    {updating ? t('mods.updating') : t('mods.update.all', { n: mods.updates.length })}
  </Button>
{/snippet}

{#if app.profile && mods.list}
  <Panel
    title={t('mods.own', { profile: app.profileName(app.profile) })}
    note={mods.updates.length > 1 ? '' : count(own.length)}
    action={mods.updates.length > 1 ? updateAll : undefined}
  >
    {#each own as mod (mod.file)}
      <ModRow
        {mod}
        onenable={(enabled) => void mods.enable(mod, enabled)}
        onremove={() => (removing = mod)}
      />
    {:else}
      <Row><p class="soft">{t('mods.own.none')}</p></Row>
    {/each}
  </Panel>

  <Panel title={t('mods.base', { version })} note={count(base.length)}>
    {#each base as mod (mod.projectId)}
      <ModRow {mod} onenable={(enabled) => enableBase(mod, enabled)} />
    {/each}
    {#each missing as title (title)}
      <Row>
        <p>{title} <small>{t('mods.base.missing')}</small></p>
        <Icon name="alert" />
      </Row>
    {/each}
    {#if app.version?.status !== 'ready'}
      <Row><p class="soft">{t('mods.base.none', { version })}</p></Row>
    {/if}
  </Panel>
{/if}

{#if removing}
  <Confirm
    title={t('mods.remove.title', { title: removing.title })}
    text={t('mods.remove.text')}
    action={t('versions.remove')}
    onconfirm={remove}
    onclose={() => (removing = null)}
  />
{/if}

{#if accounts}
  <Confirm
    title={t('mods.accounts.title')}
    text={t('mods.accounts.text')}
    action={t('mods.accounts.action')}
    onconfirm={disableAccounts}
    onclose={() => (accounts = null)}
  />
{/if}

<style>
  .soft {
    color: var(--text-soft);
  }
</style>
