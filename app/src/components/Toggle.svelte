<script lang="ts">
  import { t } from '../lib/i18n.svelte';

  // Windows 11 toggle switch (40 × 20). With `label` it also shows "On"/"Off" on its left, as
  // in the settings cards; the quick flyout uses the bare switch inside a clickable row.
  let {
    checked,
    label = false,
    name,
    interactive = true,
    onchange,
  }: {
    checked: boolean;
    label?: boolean;
    /** Accessible name. */
    name: string;
    /** False when a surrounding row handles the click. */
    interactive?: boolean;
    onchange?: (checked: boolean) => void;
  } = $props();
</script>

{#snippet track()}
  <span class="track" class:on={checked}><span class="knob"></span></span>
{/snippet}

<span class="toggle">
  {#if label}<span class="state">{t(checked ? 'settings.on' : 'settings.off')}</span>{/if}
  {#if interactive}
    <button
      class="switch"
      role="switch"
      aria-checked={checked}
      aria-label={name}
      data-nav
      onclick={() => onchange?.(!checked)}
    >
      {@render track()}
    </button>
  {:else}
    {@render track()}
  {/if}
</span>

<style>
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }
  .state {
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
  }
  .switch {
    display: grid;
    padding: 0;
    background: none;
    border: 0;
    border-radius: 10px;
  }
  .switch:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 2px;
  }
  .track {
    position: relative;
    flex: none;
    width: 40px;
    height: 20px;
    box-sizing: border-box;
    display: block;
    border-radius: 10px;
    background: var(--zuno-color-subtle);
    box-shadow: inset 0 0 0 1px var(--zuno-color-toggle-off-knob);
    transition:
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .track.on {
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    box-shadow: var(--zuno-shadow-toggle);
  }
  .knob {
    position: absolute;
    top: 4px;
    left: 4px;
    width: 12px;
    height: 12px;
    border-radius: 6px;
    background: var(--zuno-color-toggle-off-knob);
    transition:
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      width var(--zuno-motion-duration-faster) var(--zuno-motion-easing-spring),
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .on .knob {
    background: var(--zuno-color-text-on-accent);
    transform: translateX(20px);
  }
  .switch:hover .knob,
  :global(.hover-toggle:hover) .knob {
    transform: scale(1.167);
  }
  .switch:hover .on .knob,
  :global(.hover-toggle:hover) .on .knob {
    transform: translateX(20px) scale(1.167);
  }
  .switch:active .knob,
  :global(.hover-toggle:active) .knob {
    width: 15px;
  }
  .switch:active .on .knob,
  :global(.hover-toggle:active) .on .knob {
    transform: translateX(17px);
  }
</style>
