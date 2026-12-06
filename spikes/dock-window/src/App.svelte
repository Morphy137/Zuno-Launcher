<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';

  // Body path from the v6 design (B = 420); the window adds an 8 px shadow pad on 3 sides.
  const BODY =
    'M0 0 A24 24 0 0 1 24 24 L24 52 A12 12 0 0 0 36 64 L432 64 A12 12 0 0 0 444 52 L444 24 A24 24 0 0 1 468 0 Z';

  let material = $state('none');

  onMount(() => {
    invoke('backdrop').then((m) => (material = m));
    // Report the first presented frame after a reveal so Rust can log reveal latency.
    const unlisten = listen('dock:revealed', (e) =>
      requestAnimationFrame(() => requestAnimationFrame(() => invoke('frame_presented', { token: e.payload }))),
    );
    const over = (e) => !e.relatedTarget && invoke('pointer_enter');
    const out = (e) => !e.relatedTarget && invoke('pointer_leave');
    window.addEventListener('mouseover', over);
    window.addEventListener('mouseout', out);
    invoke('ready');
    return () => {
      unlisten.then((f) => f());
      window.removeEventListener('mouseover', over);
      window.removeEventListener('mouseout', out);
    };
  });
</script>

<svg class:material={material !== 'none'} width="484" height="72" viewBox="-8 0 484 72" aria-hidden="true">
  <path d={BODY} />
</svg>

<style>
  :global(:root) {
    --zuno-surface: #f3f3f3;
    --zuno-surface-translucent: rgb(243 243 243 / 0.55);
    --zuno-shadow: rgb(0 0 0 / 0.16);
  }
  :global(html),
  :global(body) {
    margin: 0;
    overflow: hidden;
    background: transparent;
    user-select: none;
  }
  svg {
    display: block;
  }
  path {
    fill: var(--zuno-surface);
    filter: drop-shadow(0 1px 3px var(--zuno-shadow));
  }
  .material path {
    fill: var(--zuno-surface-translucent);
  }
</style>
