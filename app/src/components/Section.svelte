<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../lib/i18n.svelte';
  import Glyph from './Glyph.svelte';

  let {
    title,
    collapsed,
    ontoggle,
    hint = '',
    aside,
    children,
  }: {
    title: string;
    collapsed: boolean;
    ontoggle: () => void;
    hint?: string;
    aside?: Snippet;
    children: Snippet;
  } = $props();
</script>

<section>
  <header>
    <button
      class="toggle"
      data-nav
      aria-expanded={!collapsed}
      aria-label={t(collapsed ? 'section.expand' : 'section.collapse', { name: title })}
      onclick={ontoggle}
    >
      <span class="chevron" class:collapsed><Glyph name="chevronDown" size={12} /></span>
      <span class="title">{title}</span>
      {#if hint && collapsed}<span class="hint">· {hint}</span>{/if}
    </button>
    {#if aside}{@render aside()}{/if}
  </header>
  <!-- Height animates through the grid track; the body stays mounted so it can fade out. -->
  <div class="collapse" class:collapsed inert={collapsed}>
    <div class="clip"><div class="body">{@render children()}</div></div>
  </div>
</section>

<style>
  header {
    display: flex;
    align-items: center;
    padding: 0 4px;
    color: var(--zuno-color-text-secondary);
    font-size: var(--zuno-font-size-caption);
  }
  .toggle {
    flex: 1;
    min-width: 0;
    height: 19px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    font: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    cursor: default;
  }
  .toggle:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 2px;
  }
  .chevron {
    display: grid;
    color: var(--zuno-color-text-secondary);
    transition: transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-spring);
  }
  .chevron.collapsed {
    transform: rotate(-90deg);
  }
  .title {
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
  }
  .hint {
    color: var(--zuno-color-text-tertiary);
  }
  .collapse {
    display: grid;
    grid-template-rows: 1fr;
    opacity: 1;
    transition:
      grid-template-rows var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce),
      opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .collapse.collapsed {
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-exit);
  }
  .clip {
    min-height: 0;
    overflow: hidden;
  }
  /* The 12px header gap lives inside the clip so a collapsed section leaves no gap behind. */
  .body {
    display: flex;
    flex-direction: column;
    padding-top: 12px;
    transition: transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce);
  }
  .collapse.collapsed .body {
    transform: translateY(-6px);
  }
</style>
