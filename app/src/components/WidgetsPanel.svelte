<script lang="ts">
  import { setSection } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import Glyph from './Glyph.svelte';

  let { collapsed }: { collapsed: boolean } = $props();
</script>

{#if collapsed}
  <aside class="rail" data-tauri-drag-region>
    <button
      class="rail-btn"
      data-nav
      title={t('widgets.expand')}
      aria-label={t('widgets.expand')}
      onclick={() => setSection('widgets', { collapsed: false })}
    >
      <Glyph name="chevronLeft" size={14} />
    </button>
  </aside>
{:else}
  <aside class="panel" data-tauri-drag-region>
    <header data-tauri-drag-region>
      <h2>{t('widgets.title')}</h2>
      <button class="icon" disabled title={t('widgets.add')} aria-label={t('widgets.add')}>
        <Glyph name="add" size={16} />
      </button>
      <button
        class="icon secondary"
        data-nav
        title={t('widgets.collapse')}
        aria-label={t('widgets.collapse')}
        onclick={() => setSection('widgets', { collapsed: true })}
      >
        <Glyph name="chevronRight" size={14} />
      </button>
    </header>
    <p class="empty">{t('widgets.empty')}</p>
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
  }
  .rail {
    box-sizing: border-box;
    flex: none;
    width: 56px;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding-top: 24px;
    background: var(--zuno-color-panel);
  }
  .rail-btn {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .rail-btn:hover {
    background: var(--zuno-color-card);
    transform: translateX(-2px);
  }
  .rail-btn:active {
    transform: scale(0.93);
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 19px;
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
  }
  /* Bare glyphs as in the design; padding and a negative margin enlarge the hit area without moving them. */
  .icon {
    display: grid;
    padding: 6px;
    margin: -6px;
    color: var(--zuno-color-glyph);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .icon.secondary {
    color: var(--zuno-color-text-secondary);
  }
  .icon:hover:not(:disabled) {
    background: var(--zuno-color-card);
    transform: scale(1.1);
  }
  .icon:active:not(:disabled) {
    transform: scale(0.92);
  }
  /* No widget catalog yet: the button keeps its designed look but does nothing. */
  .icon:disabled {
    cursor: default;
  }
  .icon:focus-visible,
  .rail-btn:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
  }
  /* No widgets exist yet: the empty state keeps the card styling widgets will use. */
  .empty {
    margin: 0;
    padding: 12px;
    border-radius: 8px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card-raised);
  }
</style>
