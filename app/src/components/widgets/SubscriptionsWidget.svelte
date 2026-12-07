<script lang="ts">
  import type { SubscriptionView } from '../../lib/bridge';
  import { t } from '../../lib/i18n.svelte';
  import AppIcon from '../AppIcon.svelte';
  import Glyph from '../Glyph.svelte';
  import { renewalLabel } from './subscriptions';

  /** Subscriptions widget body: entries by nearest renewal; a click edits one, + adds one. */
  let {
    entries,
    onedit,
  }: { entries: SubscriptionView[]; onedit: (entry: SubscriptionView | null) => void } = $props();
</script>

<header>
  <h3>{t('widgets.subscriptions')}</h3>
  <button
    class="add"
    data-nav
    title={t('widgets.subscriptions.add')}
    aria-label={t('widgets.subscriptions.add')}
    onclick={() => onedit(null)}
  >
    <Glyph name="plus" size={14} />
  </button>
</header>
{#each entries as entry (entry.id)}
  <button class="row" data-nav title={t('widgets.subscriptions.edit', { name: entry.name })} onclick={() => onedit(entry)}>
    {#if entry.icon}
      <AppIcon kind="app" icon={entry.icon} size={16} />
    {:else}
      <span class="initial" aria-hidden="true">{entry.name.slice(0, 1).toUpperCase()}</span>
    {/if}
    <span class="name">{entry.name}</span>
    <span class="when" class:soon={entry.days <= 3}>{renewalLabel(entry.days)}</span>
  </button>
{:else}
  <button class="empty" data-nav onclick={() => onedit(null)}>{t('widgets.subscriptions.empty')}</button>
{/each}

<style>
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 20px;
    padding-right: 28px;
  }
  h3 {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: var(--zuno-font-size-caption);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .add {
    width: 24px;
    height: 24px;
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
  .add:hover {
    background: var(--zuno-color-subtle-hover);
    transform: scale(1.1) rotate(90deg);
  }
  .add:active {
    transform: scale(0.9);
  }
  .row,
  .empty {
    box-sizing: border-box;
    width: calc(100% + 12px);
    margin: 0 -6px;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 6px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .row + .row {
    margin-top: -4px;
  }
  .row:hover,
  .empty:hover {
    background: var(--zuno-color-subtle-hover);
    transform: translateX(2px);
  }
  .row:active,
  .empty:active {
    transform: scale(0.98);
  }
  .empty {
    height: auto;
    padding: 4px 6px;
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-secondary);
  }
  .initial {
    flex: none;
    width: 16px;
    height: 16px;
    display: grid;
    place-items: center;
    font-size: 10px;
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-on-accent);
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    border-radius: 4px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .when {
    flex: none;
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-secondary);
  }
  .when.soon {
    color: var(--zuno-color-accent-glyph);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .add:focus-visible,
  .row:focus-visible,
  .empty:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 0;
  }
</style>
