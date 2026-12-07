<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { GlyphName } from '../lib/icons';
  import Glyph from './Glyph.svelte';

  // Windows 11 settings card (v8 SA): 60 px, icon, title + description, trailing control. With
  // `onclick` the whole card is a button (drill-in cards such as Dock › Sections).
  let {
    icon,
    title,
    description,
    error = false,
    onclick,
    children,
  }: {
    icon: GlyphName;
    title: string;
    description?: string;
    /** Shows the description as an error message. */
    error?: boolean;
    onclick?: () => void;
    children?: Snippet;
  } = $props();
</script>

{#snippet body()}
  <Glyph name={icon} size={18} />
  <span class="text">
    <span class="title">{title}</span>
    {#if description}<span class="desc" class:error role={error ? 'alert' : undefined}>{description}</span>{/if}
  </span>
  {@render children?.()}
{/snippet}

{#if onclick}
  <button class="card clickable" data-nav {onclick}>{@render body()}</button>
{:else}
  <div class="card">{@render body()}</div>
{/if}

<style>
  .card {
    flex: none;
    width: 100%;
    height: 60px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 0 16px;
    font: inherit;
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-setting-card);
  }
  .card > :global(.glyph) {
    color: var(--zuno-color-glyph);
  }
  .clickable {
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .clickable:hover {
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-top));
    transform: translateY(-1px);
  }
  .clickable:active {
    transform: scale(0.985);
  }
  .clickable:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .title,
  .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    font-size: var(--zuno-font-size-control);
    line-height: 18px;
  }
  .desc {
    font-size: var(--zuno-font-size-small);
    line-height: 15px;
    color: var(--zuno-color-text-secondary);
  }
  .desc.error {
    color: var(--zuno-color-danger);
  }
</style>
