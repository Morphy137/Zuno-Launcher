<script lang="ts">
  import { setWidgetsOpen } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import Glyph from './Glyph.svelte';

  let { open }: { open: boolean } = $props();
</script>

{#if open}
  <aside class="panel">
    <header>
      <h2>{t('widgets.title')}</h2>
      <button class="icon" disabled title={t('widgets.add')} aria-label={t('widgets.add')}>
        <Glyph name="add" size={16} />
      </button>
      <button
        class="icon"
        data-nav
        title={t('widgets.collapse')}
        aria-label={t('widgets.collapse')}
        onclick={() => setWidgetsOpen(false)}
      >
        <Glyph name="chevronRight" size={14} />
      </button>
    </header>
    <p class="empty">{t('widgets.empty')}</p>
  </aside>
{:else}
  <aside class="rail">
    <button class="icon" data-nav title={t('widgets.expand')} aria-label={t('widgets.expand')} onclick={() => setWidgetsOpen(true)}>
      <Glyph name="chevronLeft" size={14} />
    </button>
  </aside>
{/if}

<style>
  .panel {
    box-sizing: border-box;
    flex: none;
    width: 279px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 18px;
    background: var(--zuno-color-panel);
    border-left: 1px solid var(--zuno-color-stroke);
  }
  .rail {
    flex: none;
    width: 40px;
    display: flex;
    justify-content: center;
    padding-top: 14px;
    background: var(--zuno-color-panel);
    border-left: 1px solid var(--zuno-color-stroke);
  }
  header {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .icon {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    color: var(--zuno-color-text-primary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
  }
  .icon:hover:not(:disabled) {
    background: var(--zuno-color-card);
  }
  .icon:disabled {
    opacity: 0.4;
  }
  .icon:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
  }
  .empty {
    margin: 24px 8px;
    text-align: center;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-tertiary);
  }
</style>
