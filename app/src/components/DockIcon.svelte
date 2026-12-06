<script lang="ts">
  import { dockIcons, type DockIconName } from '../lib/dockIcons';

  let { name, size }: { name: DockIconName; size: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 20 20" fill="currentColor" aria-hidden="true" focusable="false">
  <path d={dockIcons[name]} />
</svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
