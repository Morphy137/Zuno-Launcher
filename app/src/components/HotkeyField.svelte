<script lang="ts">
  import { acceleratorFrom, prettyAccelerator } from '../lib/hotkey';
  import { t } from '../lib/i18n.svelte';

  let {
    label,
    hotkey,
    save,
  }: { label: string; hotkey: string; save: (accelerator: string) => Promise<void> } = $props();

  const id = `hotkey-${Math.random().toString(36).slice(2)}`;
  let recording = $state(false);
  let failed = $state(false);

  async function onkeydown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      recording = false;
      return;
    }
    const accelerator = acceleratorFrom(e);
    if (!accelerator) return;
    recording = false;
    try {
      await save(accelerator);
      failed = false;
    } catch {
      failed = true;
    }
  }
</script>

<div class="field">
  <span {id}>{label}</span>
  <button
    class="hotkey"
    class:recording
    aria-labelledby={id}
    title={t('settings.hotkey.hint')}
    onclick={() => ((recording = true), (failed = false))}
    onblur={() => (recording = false)}
    onkeydowncapture={onkeydown}
  >
    {recording ? t('settings.hotkey.recording') : prettyAccelerator(hotkey)}
  </button>
</div>
{#if failed}<p class="error">{t('settings.hotkey.error')}</p>{/if}

<style>
  .field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 4px;
    font-size: var(--zuno-font-size-caption);
  }
  .hotkey {
    min-width: 130px;
    padding: 4px 8px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: inherit;
    background: var(--zuno-color-card-solid);
    border: 1px solid var(--zuno-color-stroke-strong);
    border-radius: var(--zuno-radius-control);
  }
  .hotkey.recording {
    border-color: var(--zuno-color-accent);
    color: var(--zuno-color-accent);
  }
  .hotkey:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .error {
    margin: 0;
    padding: 0 4px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-danger);
  }
</style>
