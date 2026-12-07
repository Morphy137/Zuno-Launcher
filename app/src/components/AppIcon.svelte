<script lang="ts">
  import type { ItemKind } from '../lib/bridge';
  import { appIconSources } from '../lib/icon-scheme.svelte';
  import Glyph from './Glyph.svelte';

  let { kind, icon, size = 32 }: { kind: ItemKind; icon: string | null; size?: number } = $props();

  const sources = $derived(icon ? appIconSources(icon) : null);
</script>

{#if kind === 'app' && sources}
  <img
    src={sources.src}
    srcset={sources.srcset}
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
