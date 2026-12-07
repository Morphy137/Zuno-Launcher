<script lang="ts">
  import type { RunningSetView } from '../../lib/bridge';
  import { t } from '../../lib/i18n.svelte';

  /** Running sets widget body: one row per running set ("5 of 7 apps open · 2 monitors"). */
  let { sets, onopen }: { sets: RunningSetView[]; onopen: (setId: string) => void } = $props();
</script>

{#each sets as set (set.setId)}
  <button class="row" data-nav onclick={() => onopen(set.setId)}>
    <span class="head">
      <span class="dot live"></span>
      <span class="name">{t('widgets.running.name', { name: set.name })}</span>
    </span>
    <span class="detail">
      {t('widgets.running.detail', { open: set.open, total: set.total })}{set.monitors > 1
        ? ` · ${t('widgets.running.monitors', { count: set.monitors })}`
        : ''}
    </span>
  </button>
{:else}
  <div class="row idle">
    <span class="head">
      <span class="dot"></span>
      <span class="name muted">{t('widgets.running.none')}</span>
    </span>
    <span class="detail">{t('widgets.running.hint')}</span>
  </div>
{/each}

<style>
  .row {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
    margin: -4px -6px;
    width: calc(100% + 12px);
    padding: 4px 6px;
    font: inherit;
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .row + .row {
    margin-top: 2px;
  }
  button.row:hover {
    background: var(--zuno-color-subtle-hover);
    transform: translateX(2px);
  }
  button.row:active {
    transform: scale(0.98);
  }
  button.row:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding-right: 24px;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--zuno-color-text-tertiary);
  }
  .dot.live {
    background: var(--zuno-color-success);
    box-shadow: var(--zuno-shadow-success);
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--zuno-font-size-caption);
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
  }
  .name.muted {
    color: var(--zuno-color-text-secondary);
  }
  .detail {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-secondary);
  }
</style>
