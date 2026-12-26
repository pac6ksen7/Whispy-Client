<script lang="ts">
  import { game } from '../game.svelte';
  import { t } from '../i18n/index.svelte';
  import Confirm from './Confirm.svelte';
</script>

{#if game.crash}
  <Confirm
    title={t('crash.title', { version: game.crash.version })}
    text={t(`crash.${game.crash.cause}`)}
    details={game.crash.details}
    action={t('crash.open')}
    cancel={t('crash.close')}
    stay
    onconfirm={() => game.openReport()}
    onclose={() => void game.forgetCrash()}
  />
{/if}
