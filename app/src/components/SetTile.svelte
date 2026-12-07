<script lang="ts">
  import type { ItemView } from '../lib/bridge';
  import AppIcon from './AppIcon.svelte';

  let {
    name,
    preview,
    onopen,
    oncontext,
    width = 126,
    height = 84,
  }: {
    name: string;
    preview: ItemView[];
    onopen: () => void;
    oncontext: (event: MouseEvent | KeyboardEvent, anchor: HTMLElement) => void;
    width?: number;
    height?: number;
  } = $props();
</script>

<button
  class="tile"
  data-nav
  style:width="{width}px"
  style:height="{height}px"
  title={name}
  onclick={onopen}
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
  <span class="folder" aria-hidden="true">
    {#each preview as item (item.id)}
      <AppIcon kind={item.kind} icon={item.icon} size={13} />
    {/each}
  </span>
  <span class="label">{name}</span>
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
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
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
  /* Spring lift on hover, crisp squish on press. */
  .tile:hover {
    transform: translateY(-3px);
  }
  .tile:active {
    transform: scale(0.94);
    transition-duration: var(--zuno-motion-duration-faster);
  }
  .tile:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: -1px;
  }
  /* 2x2 mini icons, as in the Windows 11 Start folder tile; the stroke is inset so it takes no room. */
  .folder {
    box-sizing: border-box;
    width: 42px;
    height: 42px;
    padding: 6px;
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
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .folder :global(img),
  .folder :global(.glyph) {
    transition: transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .tile:hover .folder,
  .tile:focus-visible .folder {
    background: var(--zuno-color-card-solid);
    transform: scale(1.08) translateY(-1px);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke),
      var(--zuno-shadow-folder);
  }
  .tile:hover .folder :global(img),
  .tile:hover .folder :global(.glyph) {
    transform: scale(1.06);
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    line-height: 16px;
  }
</style>
