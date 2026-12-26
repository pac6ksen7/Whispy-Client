<script lang="ts">
  import { untrack } from 'svelte';

  import { app } from '../app.svelte';
  import { browse } from '../browse.svelte';
  import { compact, hasKey, t } from '../i18n/index.svelte';
  import { installs } from '../installs.svelte';
  import { SORTS } from '../ipc';
  import { mods } from '../mods.svelte';
  import Button from './Button.svelte';
  import ModIcon from './ModIcon.svelte';
  import Panel from './Panel.svelte';
  import Row from './Row.svelte';
  import Select from './Select.svelte';
  import TextField from './TextField.svelte';

  /** Kategorie modów w Modrinth. */
  const CATEGORIES = [
    'adventure', 'cursed', 'decoration', 'economy', 'equipment', 'food', 'game-mechanics',
    'library', 'magic', 'management', 'minigame', 'mobs', 'optimization', 'social', 'storage',
    'technology', 'transportation', 'utility', 'worldgen',
  ];
  const ALL = '';
  const TYPING = 300;

  const version = $derived(app.settings.gameVersion);
  const ready = $derived(app.version?.status === 'ready');
  const categories = $derived([
    { value: ALL, label: t('mods.category.all') },
    ...CATEGORIES.map((value) => ({ value, label: categoryName(value) })).sort((a, b) =>
      a.label.localeCompare(b.label, app.settings.language),
    ),
  ]);
  const sorts = $derived(SORTS.map((value) => ({ value, label: t(`mods.sort.${value}`) })));
  let text = browse.text;

  function categoryName(name: string): string {
    const key = `category.${name}`;
    return hasKey(key) ? t(key) : name;
  }

  $effect(() => {
    // Na dalsze litery warto poczekać. Zmiana listy szuka od razu.
    const delay = browse.text === text ? 0 : TYPING;
    text = browse.text;
    void [browse.category, browse.sort];
    const wanted = version;
    untrack(() => void browse.search(wanted, delay));
  });

  /** Odmiana słowa zależy od liczby, którą widać, a „1 mln” odmienia się jak „pobrań”. */
  const downloads = (n: number) =>
    t('mods.downloads', { n: n < 1000 ? n : 1000, count: compact(n) });
</script>

<div class="filters">
  <TextField type="search" label={t('mods.search')} bind:value={browse.text} />
  <Select
    down
    label={t('mods.category')}
    value={browse.category ?? ALL}
    options={categories}
    onchange={(category) => (browse.category = category || null)}
  />
  <Select
    down
    label={t('mods.sort')}
    value={browse.sort}
    options={sorts}
    onchange={(sort) => (browse.sort = sort)}
  />
</div>

{#if !ready}
  <Panel title={t('versions.none')}>
    <Row>
      <p class="soft">{t('mods.first', { version })}</p>
      <Button disabled={installs.version !== null} onclick={() => void installs.start(version)}>
        {installs.version === version ? `${installs.percent}%` : t('mods.first.action')}
      </Button>
    </Row>
  </Panel>
{/if}

<Panel
  title={t('mods.results', { version })}
  note={browse.state === 'ready' ? t('mods.results.count', { n: browse.total }) : ''}
>
  {#each browse.hits as hit (hit.projectId)}
    <div class="hit">
      <Row>
        <div class="mod">
          <ModIcon url={hit.iconUrl} />
          <div class="text">
            <p>{hit.title} <span>{t('mods.author', { author: hit.author })}</span></p>
            <p class="soft description">{hit.description}</p>
            <p class="soft">{downloads(hit.downloads)}</p>
          </div>
        </div>
        {#if mods.has(hit.projectId)}
          <Button class="add" disabled>{t('mods.added')}</Button>
        {:else if mods.working.includes(hit.projectId)}
          <Button class="add" disabled>{t('mods.adding')}</Button>
        {:else}
          <Button
            class="add"
            aria-label={t('mods.add.label', { title: hit.title })}
            disabled={!ready}
            onclick={() => void mods.add(hit.projectId)}
          >
            {t('mods.add')}
          </Button>
        {/if}
      </Row>
    </div>
  {/each}
  {#if browse.state === 'failed'}
    <Row>
      <p class="soft" role="status">{t('mods.results.failed')}</p>
      <Button onclick={() => void browse.search(version)}>{t('mods.results.retry')}</Button>
    </Row>
  {:else if browse.state === 'loading'}
    <Row><p class="soft" role="status">{t('mods.loading')}</p></Row>
  {:else if browse.hits.length === 0}
    <Row><p class="soft" role="status">{t('mods.results.none')}</p></Row>
  {:else if browse.hits.length < browse.total}
    <Row>
      <p class="soft"></p>
      <Button onclick={() => void browse.more(version)}>{t('mods.results.more')}</Button>
    </Row>
  {/if}
</Panel>

<style>
  .filters {
    display: flex;
    gap: 10px;
  }

  /* Wiersze poza ekranem nie są układane ani rysowane. */
  .hit {
    content-visibility: auto;
    contain-intrinsic-height: auto 100px;
  }

  .hit + :global(*) {
    border-top: 2px solid var(--line);
  }

  .mod {
    display: flex;
    gap: 16px;
    min-width: 0;
  }

  .text {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  span,
  .soft {
    color: var(--text-soft);
  }

  .description {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .hit :global(.add) {
    flex: none;
    min-width: 132px;
  }
</style>
