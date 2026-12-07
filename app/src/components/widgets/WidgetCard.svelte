<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import Glyph from '../Glyph.svelte';

  /**
   * Shell of one widget in the expanded panel: the v9 card (gradient, stroke, raised shadow) and
   * the widget menu button, which shows on hover or keyboard focus.
   */
  let {
    label,
    onmenu,
    children,
  }: {
    /** Accessible name of the widget (also names its menu). */
    label: string;
    onmenu: (event: MouseEvent | KeyboardEvent, anchor: HTMLElement) => void;
    children: Snippet;
  } = $props();
</script>

<section
  class="card"
  aria-label={label}
  oncontextmenu={(e) => {
    e.preventDefault();
    onmenu(e, e.currentTarget);
  }}
>
  {@render children()}
  <button
    class="menu"
    data-nav
    title={t('widgets.menu', { name: label })}
    aria-label={t('widgets.menu', { name: label })}
    aria-haspopup="menu"
    onclick={(e) => onmenu(e, e.currentTarget)}
  >
    <Glyph name="more" size={14} />
  </button>
</section>

<style>
  .card {
    position: relative;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: 8px;
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card-raised);
  }
  .menu {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-text-secondary);
    background: var(--zuno-color-card-solid);
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke);
    opacity: 0;
    transform: scale(0.9);
    transition:
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .card:hover .menu,
  .card:focus-within .menu {
    opacity: 1;
    transform: none;
  }
  .menu:hover {
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-popup);
  }
  .menu:active {
    transform: scale(0.9);
  }
  .menu:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
</style>
