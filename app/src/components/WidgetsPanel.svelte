<script lang="ts">
  import { setSection } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import { shift } from '../lib/motion';
  import Glyph from './Glyph.svelte';

  let { collapsed }: { collapsed: boolean } = $props();
</script>

<aside class="widgets" class:collapsed data-tauri-drag-region>
  <header data-tauri-drag-region>
    {#if !collapsed}
      <h2 in:shift={{ size: 'fast', ease: 'enter', dx: 8 }}>{t('widgets.title')}</h2>
      <button
        class="icon"
        disabled
        title={t('widgets.add')}
        aria-label={t('widgets.add')}
        in:shift={{ size: 'fast', ease: 'enter', dx: 8 }}
      >
        <Glyph name="add" size={16} />
      </button>
    {/if}
    <button
      class="toggle-btn"
      data-nav
      title={t(collapsed ? 'widgets.expand' : 'widgets.collapse')}
      aria-label={t(collapsed ? 'widgets.expand' : 'widgets.collapse')}
      onclick={() => setSection('widgets', { collapsed: !collapsed })}
    >
      <span class="arrow" class:collapsed>
        <Glyph name="chevronLeft" size={14} />
      </span>
    </button>
  </header>
  {#if !collapsed}
    <div class="body" in:shift={{ size: 'fast', ease: 'enter', dx: 10 }}>
      <p class="empty">{t('widgets.empty')}</p>
    </div>
  {/if}
</aside>

<style>
  .widgets {
    box-sizing: border-box;
    flex: none;
    width: 280px;
    min-width: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 23px 16px 18px;
    background: var(--zuno-color-panel);
  }
  .widgets.collapsed {
    width: 80px;
    padding: 12px 23px 16px 23px;
  }
  header {
    flex: none;
    height: 34px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .icon,
  .toggle-btn {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-glyph);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .toggle-btn {
    margin-left: auto;
    color: var(--zuno-color-text-secondary);
  }
  .arrow {
    display: grid;
    transition: transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-spring);
  }
  /* Expanded: chevronLeft (<) collapses left. Collapsed: rotated 180 deg (>) expands right. */
  .arrow.collapsed {
    transform: rotate(180deg);
  }
  .icon:hover:not(:disabled),
  .toggle-btn:hover {
    background: var(--zuno-color-subtle-hover);
    transform: scale(1.08);
  }
  .icon:active:not(:disabled),
  .toggle-btn:active {
    transform: scale(0.92);
  }
  /* No widget catalog yet: the button keeps its designed look but does nothing. */
  .icon:disabled {
    cursor: default;
  }
  .icon:focus-visible,
  .toggle-btn:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .body {
    min-width: 220px;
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
