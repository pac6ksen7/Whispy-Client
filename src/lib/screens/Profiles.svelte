<script lang="ts">
  import { app } from '../app.svelte';
  import Button from '../components/Button.svelte';
  import Confirm from '../components/Confirm.svelte';
  import Icon from '../components/Icon.svelte';
  import NameDialog from '../components/NameDialog.svelte';
  import Page from '../components/Page.svelte';
  import Panel from '../components/Panel.svelte';
  import Row from '../components/Row.svelte';
  import { game } from '../game.svelte';
  import { size, t } from '../i18n/index.svelte';
  import { ipc, type Profile } from '../ipc';

  type Dialog =
    | { kind: 'new' }
    | { kind: 'rename' | 'duplicate'; profile: Profile }
    | { kind: 'remove'; profile: Profile; size: number; worlds: number };

  let dialog = $state.raw<Dialog | null>(null);
  const close = () => (dialog = null);

  const versions = $derived(
    app.gameVersions.map(({ id }) => ({
      id,
      profiles: app.profiles.filter(({ version }) => version === id),
    })),
  );

  async function create(name: string, version: string) {
    const profile = await ipc.createProfile(name, version);
    await app.reloadProfiles();
    await app.choose(profile);
  }

  async function rename(profile: Profile, name: string) {
    await ipc.renameProfile(profile.id, name);
    await app.reloadProfiles();
  }

  async function duplicate(profile: Profile, name: string) {
    await ipc.duplicateProfile(profile.id, name);
    await app.reloadProfiles();
  }

  async function remove(profile: Profile) {
    await ipc.removeProfile(profile.id);
    await app.reloadProfiles();
  }

  async function askToRemove(profile: Profile) {
    try {
      const contents = await ipc.profileContents(profile.id);
      // Liczenie dużego folderu trwa, a w tym czasie mogło się otworzyć inne okno.
      dialog ??= { kind: 'remove', profile, ...contents };
    } catch (error) {
      app.fail(error);
    }
  }

  async function openFolder(profile: Profile) {
    try {
      await ipc.openProfileFolder(profile.id);
    } catch (error) {
      app.fail(error);
    }
  }
</script>

{#snippet icon(name: 'edit' | 'copy' | 'folder' | 'trash', label: string, onclick: () => void, disabled = false)}
  <Button class="icon" aria-label={label} title={label} {disabled} {onclick}>
    <Icon {name} />
  </Button>
{/snippet}

<Page>
  <div class="top">
    <Button onclick={() => (dialog = { kind: 'new' })}>
      <Icon name="plus" />{t('profiles.new')}
    </Button>
  </div>
  {#each versions as { id, profiles } (id)}
    <Panel title={t('profiles.version', { version: id })}>
      {#each profiles as profile (profile.id)}
        <Row>
          <p>{app.profileName(profile)}</p>
          <div class="actions">
            {#if profile.id === app.profile?.id}
              <span class="chosen"><Icon name="check" />{t('profiles.chosen')}</span>
            {:else}
              <Button
                aria-label={t('profiles.choose.label', { name: app.profileName(profile) })}
                onclick={() => void app.choose(profile)}
              >
                {t('profiles.choose')}
              </Button>
            {/if}
            {@render icon(
              'edit',
              t('profiles.rename.label', { name: app.profileName(profile) }),
              () => (dialog = { kind: 'rename', profile }),
            )}
            {@render icon(
              'copy',
              t('profiles.duplicate.label', { name: app.profileName(profile) }),
              () => (dialog = { kind: 'duplicate', profile }),
              game.state !== 'idle',
            )}
            {@render icon(
              'folder',
              t('profiles.folder', { name: app.profileName(profile) }),
              () => void openFolder(profile),
            )}
            {#if profiles.length > 1}
              {@render icon(
                'trash',
                t('profiles.remove.label', { name: app.profileName(profile) }),
                () => void askToRemove(profile),
                game.state !== 'idle',
              )}
            {/if}
          </div>
        </Row>
      {/each}
    </Panel>
  {/each}
</Page>

{#if dialog?.kind === 'new'}
  <NameDialog
    title={t('profiles.new')}
    version={app.settings.gameVersion}
    action={t('profiles.new.action')}
    onsubmit={create}
    onclose={close}
  />
{:else if dialog?.kind === 'rename'}
  <NameDialog
    title={t('profiles.rename')}
    name={app.profileName(dialog.profile)}
    action={t('profiles.rename')}
    onsubmit={rename.bind(null, dialog.profile)}
    onclose={close}
  />
{:else if dialog?.kind === 'duplicate'}
  <NameDialog
    title={t('profiles.duplicate')}
    text={t('profiles.duplicate.text')}
    name={t('profiles.duplicate.name', { name: app.profileName(dialog.profile) }).slice(0, 40)}
    action={t('profiles.duplicate')}
    onsubmit={duplicate.bind(null, dialog.profile)}
    onclose={close}
  />
{:else if dialog?.kind === 'remove'}
  <Confirm
    title={t('profiles.remove.title', { name: app.profileName(dialog.profile) })}
    text={dialog.worlds > 0
      ? t('profiles.remove.worlds', { n: dialog.worlds, size: size(dialog.size) })
      : t('profiles.remove.text', { size: size(dialog.size) })}
    action={t('profiles.remove')}
    onconfirm={remove.bind(null, dialog.profile)}
    onclose={close}
  />
{/if}

<style>
  .top {
    display: flex;
    justify-content: flex-end;
  }

  p {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
  }

  .chosen {
    display: flex;
    gap: 10px;
    padding: 0 10px;
    color: var(--text-soft);
  }
</style>
