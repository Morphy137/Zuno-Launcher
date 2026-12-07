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
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  /* Subtle lift on hover, a press that sinks in. */
  .tile:hover {
    background: var(--zuno-color-card);
    transform: translateY(-2px);
  }
  .tile:active {
    transform: scale(0.97);
    transition-duration: var(--zuno-motion-duration-faster);
  }
  .tile:focus-visible {
    outline: 0;
    background: var(--zuno-color-card-solid);
    box-shadow: inset 0 0 0 1px var(--zuno-color-text-primary);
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
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke);
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .tile:hover .folder,
  .tile:focus-visible .folder {
    background: var(--zuno-color-card-solid);
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    line-height: 16px;
  }
</style>
