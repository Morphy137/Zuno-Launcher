<script lang="ts">
  import { glyphs, type GlyphName } from '../lib/glyphs';

  let { name, size = 16 }: { name: GlyphName; size?: number } = $props();
  const glyph = $derived(glyphs[name]);
</script>

<svg width={size} height={size} viewBox="0 0 {glyph.size} {glyph.size}" fill="currentColor" aria-hidden="true" focusable="false">
  <path d={glyph.d} />
</svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
