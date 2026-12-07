<script lang="ts">
  import type { HotkeyError } from '../lib/bridge';
  import { acceleratorFrom, acceleratorKeys } from '../lib/hotkey';
  import { t } from '../lib/i18n.svelte';
  import Glyph from './Glyph.svelte';
  import SettingCard from './SettingCard.svelte';

  // A global shortcut as key chips (Ctrl · Alt · Z) with an edit button that records a new one.
  // Rust validates by registering it: a conflict with Zuno's other shortcut or one Windows
  // refuses keeps the old shortcut and shows why in the description.
  let {
    title,
    description,
    hotkey,
    save,
  }: { title: string; description: string; hotkey: string; save: (accelerator: string) => Promise<void> } =
    $props();

  let recording = $state(false);
  let failure = $state<HotkeyError>();

  const keys = $derived(acceleratorKeys(hotkey));
  const text = $derived(
    failure
      ? t(`settings.hotkey.${failure}`)
      : recording
        ? t('settings.hotkey.recordingHint')
        : description,
  );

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
      failure = undefined;
    } catch (err) {
      failure = err === 'conflict' ? 'conflict' : 'unavailable';
    }
  }
</script>

<SettingCard icon="keyboard" {title} description={text} error={!!failure}>
  <span class="keys" aria-live="polite">
    {#if recording}
      <span class="chip recording">{t('settings.hotkey.recording')}</span>
    {:else}
      {#each keys as key, i (i)}<kbd class="chip">{key}</kbd>{/each}
    {/if}
    <button
      class="edit"
      class:active={recording}
      title={t('settings.hotkey.edit')}
      aria-label="{t('settings.hotkey.edit')}: {title}"
      data-nav
      onclick={() => ((recording = !recording), (failure = undefined))}
      onblur={() => (recording = false)}
      onkeydowncapture={onkeydown}
    >
      <Glyph name="edit" size={14} on={recording} />
    </button>
  </span>
</SettingCard>

<style>
  .keys {
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .chip {
    height: 24px;
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    padding: 0 8px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-card-solid);
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-keycap);
  }
  .chip.recording {
    font-weight: var(--zuno-font-weight-regular);
    color: var(--zuno-color-accent);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-accent),
      0 0 0 2px var(--zuno-color-accent-glow);
  }
  .edit {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .edit:hover,
  .edit.active {
    background: var(--zuno-color-subtle-hover);
  }
  .edit:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
</style>
