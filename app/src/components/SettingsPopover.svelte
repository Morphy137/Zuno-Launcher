<script lang="ts">
  import { setHotkey, setLanguage, type LanguagePref } from '../lib/bridge';
  import { acceleratorFrom, prettyAccelerator } from '../lib/hotkey';
  import { languagePref, t } from '../lib/i18n.svelte';
  import Popover from './Popover.svelte';

  let { hotkey, onclose }: { hotkey: string; onclose: () => void } = $props();

  const prefs: LanguagePref[] = ['system', 'en', 'es'];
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
      await setHotkey(accelerator);
      failed = false;
    } catch {
      failed = true;
    }
  }
</script>

<Popover label={t('settings.title')} align="right" {onclose}>
  <strong>{t('settings.title')}</strong>
  <label>
    <span>{t('settings.language')}</span>
    <select value={languagePref()} onchange={(e) => setLanguage(e.currentTarget.value as LanguagePref)}>
      {#each prefs as option (option)}
        <option value={option}>{t(`settings.language.${option}`)}</option>
      {/each}
    </select>
  </label>
  <div class="field">
    <span id="hotkey-label">{t('settings.hotkey')}</span>
    <button
      class="hotkey"
      class:recording
      aria-labelledby="hotkey-label"
      title={t('settings.hotkey.hint')}
      onclick={() => ((recording = true), (failed = false))}
      onblur={() => (recording = false)}
      onkeydowncapture={onkeydown}
    >
      {recording ? t('settings.hotkey.recording') : prettyAccelerator(hotkey)}
    </button>
  </div>
  {#if failed}<p class="error">{t('settings.hotkey.error')}</p>{/if}
</Popover>

<style>
  strong {
    padding: 2px 4px 6px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    font-weight: var(--zuno-font-weight-semibold);
  }
  label,
  .field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 4px;
    font-size: var(--zuno-font-size-caption);
  }
  select,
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
  select:focus-visible,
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
