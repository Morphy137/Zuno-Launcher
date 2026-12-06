<script lang="ts">
  import { bootData } from './lib/boot';
  import { t } from './lib/i18n.svelte';

  // Shape comes from the Rust geometry that also builds the window region.
  const notch = bootData().notch!;
  const width = notch.width + 2 * notch.pad;
  const height = notch.height + notch.pad;
</script>

<svg {width} {height} viewBox="{-notch.pad} 0 {width} {height}" role="img" aria-label={t('dock.label')}>
  <path d={notch.path} />
</svg>

<style>
  :global(body) {
    overflow: hidden;
  }
  svg {
    display: block;
  }
  path {
    fill: var(--zuno-color-surface-solid);
    filter: drop-shadow(0 1px 3px var(--zuno-color-shadow));
  }
</style>
