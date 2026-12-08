<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { flyout } from '../lib/motion';

  let {
    label,
    align = 'left',
    onclose,
    children,
  }: { label: string; align?: 'left' | 'right'; onclose: () => void; children: Snippet } = $props();

  let panel: HTMLDivElement;

  onMount(() => panel.querySelector<HTMLElement>('button, input, select')?.focus());
</script>

<svelte:window
  onpointerdown={(e) => !panel.contains(e.target as Node) && onclose()}
  onkeydowncapture={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      onclose();
    }
  }}
/>

<div
  class="popover {align}"
  role="dialog"
  aria-label={label}
  tabindex="-1"
  bind:this={panel}
  in:flyout={{ size: 'fast', ease: 'enter', from: 'bottom' }}
  out:flyout={{ size: 'faster', ease: 'exit', from: 'bottom' }}
>
  {@render children()}
</div>

<style>
  .popover {
    position: absolute;
    bottom: 48px;
    z-index: 15;
    min-width: 230px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 4px 14px var(--zuno-color-shadow-popup);
  }
  .left {
    left: 16px;
  }
  .right {
    right: 16px;
  }
</style>
