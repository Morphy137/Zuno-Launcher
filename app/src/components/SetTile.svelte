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
      <AppIcon kind={item.kind} icon={item.icon} size={14} />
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
    padding: 4px;
    box-sizing: border-box;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--zuno-radius-control);
    cursor: default;
  }
  .tile:hover {
    background: var(--zuno-color-card);
    border-color: var(--zuno-color-stroke);
  }
  .tile:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: -2px;
  }
  /* 2×2 mini icons, as in the Windows 11 Start folder tile. */
  .folder {
    box-sizing: border-box;
    width: 42px;
    height: 42px;
    padding: 6px;
    display: grid;
    grid-template-columns: repeat(2, 14px);
    grid-auto-rows: 14px;
    gap: 3px;
    background: var(--zuno-color-card-solid);
    border: 1px solid var(--zuno-color-stroke);
    border-radius: 6px;
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
