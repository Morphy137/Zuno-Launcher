<script lang="ts" module>
  /** Launch state badge on the icon: in progress, done, or failed. */
  export type TileStatus = { kind: 'busy' | 'done' | 'failed'; label: string };
</script>

<script lang="ts">
  import type { ItemView } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import { showLabels, tileMetrics } from '../lib/layout.svelte';
  import { pressBounce } from '../lib/motion';
  import AppIcon from './AppIcon.svelte';
  import Glyph from './Glyph.svelte';

  let {
    item,
    onopen,
    oncontext,
    width,
    height,
    iconSize,
    status,
  }: {
    item: ItemView;
    onopen: () => void;
    oncontext: (event: MouseEvent | KeyboardEvent, anchor: HTMLElement) => void;
    width?: number;
    height?: number;
    iconSize?: number;
    status?: TileStatus;
  } = $props();

  let iconEl = $state<HTMLElement>();
  // Hub grid tiles follow Personalization › Layout; callers that pass a size keep it and the label.
  const sized = $derived(width !== undefined);
  const metrics = $derived(tileMetrics());
  const labelled = $derived(sized || showLabels());

  const title = $derived(
    [item.name, item.missing ? t('item.missing') : '', status?.label ?? ''].filter(Boolean).join(' — '),
  );
</script>

<button
  class="tile"
  class:missing={item.missing}
  data-nav
  style:width="{width ?? metrics.width}px"
  style:height="{height ?? metrics.height}px"
  {title}
  onclick={() => {
    pressBounce(iconEl);
    onopen();
  }}
  oncontextmenu={(e) => {
    e.preventDefault();
    oncontext(e, e.currentTarget);
  }}
  onkeydown={(e) => {
    if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      e.preventDefault();
      oncontext(e, e.currentTarget);
    }
  }}
>
  <span class="icon" bind:this={iconEl}>
    <AppIcon kind={item.kind} icon={item.icon} size={iconSize ?? metrics.icon} />
    {#if status}
      <span class="badge {status.kind}" aria-label={status.label}>
        {#if status.kind === 'done'}<Glyph name="check" size={10} />{:else if status.kind === 'failed'}<Glyph
            name="close"
            size={10}
          />{/if}
      </span>
    {/if}
  </span>
  {#if labelled}<span class="label">{item.name}</span>{/if}
</button>

<style>
  .tile {
    position: relative;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 4px;
    box-sizing: border-box;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    background: transparent;
    border: 0;
    border-radius: var(--zuno-radius-control);
    cursor: default;
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  /* Hover and keyboard focus raise the tile onto a card (gradient, stroke, top light, lift
     shadow); the card fades in through a pseudo-element because gradients do not transition. */
  .tile::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
    opacity: 0;
    transition: opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .tile:hover::before,
  .tile:focus-visible::before {
    opacity: 1;
  }
  /* Hover expands the icon smoothly (no overshoot); a click plays one press (`pressBounce`). */
  .tile:hover .icon {
    scale: 1.1;
    filter: drop-shadow(0 2px 3px var(--zuno-color-shadow-tooltip));
  }
  .tile:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: -1px;
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    text-align: center;
    line-height: 16px;
    overflow-wrap: anywhere;
  }
  .missing {
    opacity: 0.5;
  }
  .icon {
    position: relative;
    display: flex;
    transition:
      scale var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter),
      filter var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  :global(:root[data-motion='off']) .icon {
    transition: none;
  }
  .badge {
    position: absolute;
    right: -6px;
    bottom: -4px;
    box-sizing: border-box;
    width: 14px;
    height: 14px;
    display: grid;
    place-items: center;
    color: var(--zuno-color-text-on-accent);
    border-radius: 50%;
    box-shadow: 0 0 0 2px var(--zuno-color-popup);
    animation: badge-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-enter);
  }
  .badge.done {
    background: var(--zuno-color-success);
  }
  .badge.failed {
    background: var(--zuno-color-danger);
  }
  .badge.busy {
    background: var(--zuno-color-popup);
    border: 2px solid var(--zuno-color-stroke-strong);
    border-top-color: var(--zuno-color-accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes badge-in {
    from {
      opacity: 0;
      transform: scale(0.6);
    }
  }
</style>
