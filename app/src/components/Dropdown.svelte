<script lang="ts" generics="T extends string">
  import { tick } from 'svelte';
  import { pop } from '../lib/motion';
  import Glyph from './Glyph.svelte';

  // Windows 11 ComboBox (150 × 32). The list opens over the control with the selected option
  // lined up on it; it is `position: fixed` so scrolling containers never clip it.
  let {
    value,
    options,
    name,
    disabled = false,
    onchange,
  }: {
    value: T;
    options: { value: T; label: string }[];
    /** Accessible name. */
    name: string;
    /** Read-only: shows the value, the list does not open. */
    disabled?: boolean;
    onchange: (value: T) => void;
  } = $props();

  const ITEM = 32;
  const PAD = 4;

  let button = $state<HTMLButtonElement>();
  let list = $state<HTMLDivElement>();
  let open = $state(false);
  /** Where the list opens; `originY` is the button's middle inside it, where it grows from. */
  let position = $state({ left: 0, top: 0, width: 0, originY: 0 });

  const selected = $derived(options.find((o) => o.value === value));

  async function show() {
    if (disabled || !button) return;
    const rect = button.getBoundingClientRect();
    const index = Math.max(0, options.findIndex((o) => o.value === value));
    const height = options.length * ITEM + PAD * 2;
    const top = rect.top + (rect.height - ITEM) / 2 - PAD - index * ITEM;
    const listTop = Math.min(Math.max(8, top), window.innerHeight - height - 8);
    position = { left: rect.left, top: listTop, width: rect.width, originY: rect.top + rect.height / 2 - listTop };
    open = true;
    await tick();
    list?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }

  function choose(next: T) {
    open = false;
    button?.focus();
    if (next !== value) onchange(next);
  }

  function onlistkey(e: KeyboardEvent) {
    const items = [...(list?.querySelectorAll<HTMLElement>('[role="option"]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      items[(at + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length]?.focus();
    }
  }
</script>

<svelte:window
  onpointerdown={(e) => open && !list?.contains(e.target as Node) && (open = false)}
  onkeydowncapture={(e) => {
    if (open && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      open = false;
      button?.focus();
    }
  }}
  onblur={() => (open = false)}
/>

<button
  bind:this={button}
  class="combo"
  class:disabled
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-label={name}
  aria-disabled={disabled}
  data-nav
  onclick={show}
>
  <span class="value">{selected?.label ?? ''}</span>
  <span class="chevron"><Glyph name="chevronDown" size={12} /></span>
</button>

{#if open}
  <div
    bind:this={list}
    class="list"
    role="listbox"
    tabindex="-1"
    aria-label={name}
    style:left="{position.left}px"
    style:top="{position.top}px"
    style:width="{position.width}px"
    style:transform-origin="center {position.originY}px"
    onkeydown={onlistkey}
    in:pop={{ size: 'fast', ease: 'enter', start: 0.95 }}
    out:pop={{ size: 'faster', ease: 'exit', start: 0.97 }}
  >
    {#each options as option (option.value)}
      <button
        class="option"
        role="option"
        aria-selected={option.value === value}
        onclick={() => choose(option.value)}
      >
        <span class="pill"></span>{option.label}
      </button>
    {/each}
  </div>
{/if}

<style>
  .combo {
    flex: none;
    width: 150px;
    height: 32px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 0 11px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-card-solid);
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-control);
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .combo:not(.disabled):hover {
    background: var(--zuno-color-card-top);
  }
  .combo.disabled {
    cursor: default;
  }
  .combo:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chevron {
    display: grid;
    color: var(--zuno-color-text-secondary);
  }
  .list {
    position: fixed;
    z-index: 60;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    padding: 4px;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 4px 12px var(--zuno-color-shadow-menu);
  }
  .option {
    position: relative;
    height: 32px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    padding: 0 7px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    outline: none;
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .option:hover,
  .option:focus-visible,
  .option[aria-selected='true'] {
    background: var(--zuno-color-subtle-hover);
  }
  .option:hover {
    transform: translateX(2px);
  }
  .pill {
    position: absolute;
    left: 0;
    top: 8px;
    width: 3px;
    height: 16px;
    border-radius: 2px;
    background: transparent;
  }
  [aria-selected='true'] .pill {
    background: var(--zuno-color-accent);
  }
</style>
