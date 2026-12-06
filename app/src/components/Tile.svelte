<script lang="ts">
  import type { ItemView } from '../lib/bridge';
  import { t } from '../lib/i18n.svelte';
  import AppIcon from './AppIcon.svelte';

  let {
    item,
    onopen,
    oncontext,
    width = 126,
    height = 84,
    iconSize = 32,
  }: {
    item: ItemView;
    onopen: () => void;
    oncontext: (event: MouseEvent | KeyboardEvent, anchor: HTMLElement) => void;
    width?: number;
    height?: number;
    iconSize?: number;
  } = $props();
</script>

<button
  class="tile"
  class:missing={item.missing}
  data-nav
  style:width="{width}px"
  style:height="{height}px"
  title={item.missing ? `${item.name} — ${t('item.missing')}` : item.name}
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
  <AppIcon kind={item.kind} icon={item.icon} size={iconSize} />
  <span class="label">{item.name}</span>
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
      transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .tile:hover {
    background: var(--zuno-color-card);
  }
  .tile:active {
    transform: scale(0.97);
  }
  .tile:focus-visible {
    outline: 0;
    background: var(--zuno-color-card-solid);
    box-shadow: inset 0 0 0 1px var(--zuno-color-text-primary);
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
</style>
