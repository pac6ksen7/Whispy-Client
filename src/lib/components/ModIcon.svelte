<script lang="ts">
  import Icon from './Icon.svelte';

  let { url }: { url: string | null } = $props();

  let failed = $state<string | null>(null);
</script>

<span>
  {#if url && failed !== url}
    <img
      src={url}
      alt=""
      width="48"
      height="48"
      loading="lazy"
      decoding="async"
      referrerpolicy="no-referrer"
      onerror={() => (failed = url)}
    />
  {:else}
    <Icon name="mods" />
  {/if}
</span>

<style>
  span {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    background: var(--raised);
  }

  img {
    display: block;
    object-fit: cover;
  }
</style>
