<script lang="ts">
  import { glyphs, type GlyphName } from '../lib/glyphs';

  let { name, size = 16 }: { name: GlyphName; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">
  <path d={glyphs[name]} fill-rule="evenodd" clip-rule="evenodd" />
</svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
