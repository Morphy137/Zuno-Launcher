<script lang="ts">
  import type { ItemKind } from '../lib/bridge';
  import Glyph from './Glyph.svelte';

  let { kind, icon, size = 32 }: { kind: ItemKind; icon: string | null; size?: number } = $props();

  // Rust serves the cached PNGs; the 64 px file is used on high-DPI screens.
  const base = 'http://zuno-icon.localhost/';
</script>

{#if kind === 'app' && icon}
  <img
    src="{base}{icon}-32.png"
    srcset="{base}{icon}-32.png 1x, {base}{icon}-64.png 2x"
    width={size}
    height={size}
    alt=""
    decoding="async"
    draggable="false"
  />
{:else}
  <span class="glyph {kind}" style:width="{size}px" style:height="{size}px">
    <Glyph name={kind === 'app' ? 'app' : kind} size={Math.round(size * 0.85)} />
  </span>
{/if}

<style>
  img {
    flex: none;
    display: block;
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--zuno-color-text-secondary);
  }
  .glyph.folder {
    color: var(--zuno-color-icon-folder);
  }
  .glyph.script {
    color: var(--zuno-color-icon-script);
  }
</style>
