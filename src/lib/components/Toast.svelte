<script lang="ts">
  import { app } from '../app.svelte';
  import { errorText } from '../errors';
  import { t } from '../i18n/index.svelte';
  import { enter, leave } from '../motion';
  import Icon from './Icon.svelte';
</script>

{#if app.error}
  <div class="toast" role="alert" in:enter={{ y: 28 }} out:leave={{ y: 18 }}>
    <Icon name="alert" />
    <p>
      {errorText(app.error)}
      {#if app.error.detail}<small>{app.error.detail}</small>{/if}
    </p>
    <button aria-label={t('error.close')} onclick={() => (app.error = null)}>
      <Icon name="close" />
    </button>
  </div>
{/if}

<style>
  .toast {
    --width: min(640px, calc(100% - 40px));
    position: absolute;
    z-index: 30;
    left: 50%;
    bottom: 20px;
    width: var(--width);
    margin-left: calc(var(--width) / -2);
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 16px;
    padding: 14px 16px;
    background: var(--bg);
    border: 2px solid var(--text);
  }

  small {
    display: block;
    font-size: inherit;
    color: var(--text-soft);
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }

  button {
    padding: 6px;
    color: var(--text-soft);
  }

  button:hover {
    color: var(--text);
  }
</style>
