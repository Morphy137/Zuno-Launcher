<script lang="ts">
  import type { ItemView } from '../lib/bridge';
  import { showLabels, tileMetrics } from '../lib/layout.svelte';
  import { pressBounce } from '../lib/motion';
  import AppIcon from './AppIcon.svelte';

  let {
    setId,
    name,
    preview,
    onopen,
    oncontext,
    width,
    height,
  }: {
    /** The set this folder opens; its overlay unfolds from here. */
    setId?: string;
    name: string;
    preview: ItemView[];
    onopen: () => void;
    oncontext: (event: MouseEvent | KeyboardEvent, anchor: HTMLElement) => void;
    width?: number;
    height?: number;
  } = $props();

  let folderEl = $state<HTMLElement>();
  const metrics = $derived(tileMetrics());
  const labelled = $derived(width !== undefined || showLabels());
</script>

<button
  class="tile"
  data-nav
  data-set-tile={setId}
  style:width="{width ?? metrics.width}px"
  style:height="{height ?? metrics.height}px"
  style:--folder="{width === undefined ? metrics.folder : 42}px"
  style:--folder-pad="{width === undefined ? metrics.folderPad : 6}px"
  title={name}
  onclick={() => {
    pressBounce(folderEl);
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
  <span class="folder" aria-hidden="true" bind:this={folderEl}>
    {#each preview as item (item.id)}
      <AppIcon kind={item.kind} icon={item.icon} size={width === undefined ? metrics.mini : 13} />
    {/each}
  </span>
  {#if labelled}<span class="label">{name}</span>{/if}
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
  /* Hover expands the folder smoothly (no overshoot); a click plays one press (`pressBounce`). */
  .tile:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: -1px;
  }
  /* 2x2 mini icons, as in the Windows 11 Start folder tile; the stroke is inset so it takes no room. */
  .folder {
    box-sizing: border-box;
    width: var(--folder);
    height: var(--folder);
    padding: var(--folder-pad);
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 3px;
    background: var(--zuno-color-card);
    border-radius: 6px;
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke),
      var(--zuno-shadow-card);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      scale var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .tile:hover .folder,
  .tile:focus-visible .folder {
    background: var(--zuno-color-card-solid);
    scale: 1.1;
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke),
      var(--zuno-shadow-folder);
  }
  :global(:root[data-motion='off']) .folder {
    transition: none;
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    line-height: 16px;
  }
</style>
