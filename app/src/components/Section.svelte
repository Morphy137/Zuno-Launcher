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
      <Glyph name={collapsed ? 'chevronRight' : 'chevronDown'} size={12} />
      <span class="title">{title}</span>
      {#if hint}<span class="hint">· {hint}</span>{/if}
    </button>
    {#if aside}{@render aside()}{/if}
  </header>
  {#if !collapsed}
    <div class="body">{@render children()}</div>
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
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
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 0;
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
  .title {
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
  }
  .hint {
    color: var(--zuno-color-text-tertiary);
  }
  .body {
    display: flex;
    flex-direction: column;
  }
</style>
