<script lang="ts">
  import { onMount } from 'svelte';
  import { flyout } from '../lib/motion';

  export interface MenuEntry {
    label: string;
    run: () => void;
    danger?: boolean;
    /** Draws a divider above this entry. */
    separated?: boolean;
  }

  let { x, y, entries, onclose }: { x: number; y: number; entries: MenuEntry[]; onclose: () => void } = $props();

  let menu: HTMLDivElement;
  let left = $state(0);
  let top = $state(0);

  onMount(() => {
    left = x;
    top = y;
    // Keep the menu inside the window.
    const rect = menu.getBoundingClientRect();
    left = Math.max(4, Math.min(x, window.innerWidth - rect.width - 4));
    top = Math.max(4, Math.min(y, window.innerHeight - rect.height - 4));
    menu.querySelector<HTMLElement>('button')?.focus();
  });

  function onkeydown(e: KeyboardEvent) {
    const buttons = [...menu.querySelectorAll<HTMLElement>('button')];
    const index = buttons.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') buttons[(index + 1) % buttons.length]?.focus();
    else if (e.key === 'ArrowUp') buttons[(index - 1 + buttons.length) % buttons.length]?.focus();
    else if (e.key === 'Escape' || e.key === 'Tab') onclose();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window onpointerdown={(e) => !menu.contains(e.target as Node) && onclose()} />

<div
  class="menu"
  role="menu"
  tabindex="-1"
  bind:this={menu}
  style:left="{left}px"
  style:top="{top}px"
  style:transform-origin="{x - left}px {y - top}px"
  {onkeydown}
  in:flyout={{ size: 'fast', ease: 'enter', from: y - top > 8 ? 'bottom' : 'top' }}
  out:flyout={{ size: 'faster', ease: 'exit', from: y - top > 8 ? 'bottom' : 'top' }}
>
  {#each entries as entry, i (i)}
    {#if entry.separated}<hr />{/if}
    <button
      role="menuitem"
      class:danger={entry.danger}
      onclick={() => {
        onclose();
        entry.run();
      }}>{entry.label}</button
    >
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 30;
    min-width: 180px;
    max-width: 280px;
    display: flex;
    flex-direction: column;
    padding: 4px;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 4px 14px var(--zuno-color-shadow-popup);
  }
  button {
    padding: 6px 10px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    cursor: default;
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  button:hover,
  button:focus-visible {
    outline: none;
    background: var(--zuno-color-card-solid);
    transform: translateX(2px);
  }
  button:active {
    transform: scale(0.97);
  }
  .danger {
    color: var(--zuno-color-danger);
  }
  hr {
    width: 100%;
    margin: 4px 0;
    border: 0;
    border-top: 1px solid var(--zuno-color-stroke);
  }
</style>
