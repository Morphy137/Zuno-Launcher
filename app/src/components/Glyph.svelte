<script lang="ts">
  import { fluentColor, solar, type GlyphName, type IconSvg } from '../lib/icons';

  /**
   * A UI glyph: Solar Bold Duotone in the surrounding text color. `on` (selected, active,
   * toggled) lights it up: the Fluent Color version fades in, or, for glyphs Fluent Color lacks,
   * the Solar glyph takes the accent with a soft glow.
   */
  let { name, size = 16, on = false }: { name: GlyphName; size?: number; on?: boolean } = $props();

  const svg = (icon: IconSvg) =>
    `<svg width="${size}" height="${size}" viewBox="${icon.viewBox}" aria-hidden="true" focusable="false">${icon.body}</svg>`;
  const mono = $derived(svg(solar[name]));
  const color = $derived(fluentColor[name]);
  const lit = $derived(color ? svg(color) : null);
</script>

<span class="glyph" class:on class:swap={!!lit} style:--size="{size}px" aria-hidden="true">
  <span class="mono">{@html mono}</span>
  {#if lit}<span class="lit">{@html lit}</span>{/if}
</span>

<style>
  .glyph {
    flex: none;
    display: inline-grid;
    width: var(--size);
    height: var(--size);
  }
  .mono,
  .lit {
    grid-area: 1 / 1;
    display: block;
    line-height: 0;
    transition:
      opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      filter var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .glyph :global(svg) {
    display: block;
  }
  .lit {
    opacity: 0;
    transform: scale(0.76) rotate(-8deg);
  }
  .swap.on .mono {
    opacity: 0;
    transform: scale(1.14);
  }
  .swap.on .lit {
    opacity: 1;
    transform: none;
  }
  /* No Fluent Color version: the Solar glyph lights up in the accent. */
  .on:not(.swap) .mono {
    color: var(--zuno-color-accent-glyph);
    transform: scale(1.08);
    filter: drop-shadow(0 0 2px var(--zuno-color-accent-glow));
  }
  /* Personalization › Icons: Fluent Color always... */
  :global(:root[data-icons='color']) .swap .mono {
    opacity: 0;
  }
  :global(:root[data-icons='color']) .swap .lit {
    opacity: 1;
    transform: none;
  }
  /* ...or monochrome, where a lit glyph only takes the accent. */
  :global(:root[data-icons='mono']) .swap.on .mono {
    opacity: 1;
    color: var(--zuno-color-accent-glyph);
    transform: scale(1.08);
    filter: drop-shadow(0 0 2px var(--zuno-color-accent-glow));
  }
  :global(:root[data-icons='mono']) .swap.on .lit {
    opacity: 0;
    transform: scale(0.76) rotate(-8deg);
  }
</style>
