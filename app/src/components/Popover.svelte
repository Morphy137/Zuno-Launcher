<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';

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
      e.stopImmediatePropagation();
      onclose();
    }
  }}
/>

<div class="popover {align}" role="dialog" aria-label={label} tabindex="-1" bind:this={panel}>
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
    background: var(--zuno-color-popup);
    border: 1px solid var(--zuno-color-stroke-strong);
    border-radius: var(--zuno-radius-window);
    box-shadow: 0 8px 24px var(--zuno-color-shadow-popup);
  }
  .left {
    left: 16px;
  }
  .right {
    right: 16px;
  }
</style>
