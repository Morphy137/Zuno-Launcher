<script lang="ts">
  import { setDockHotkey, setHotkey, setLanguage, type LanguagePref } from '../lib/bridge';
  import { languagePref, t } from '../lib/i18n.svelte';
  import HotkeyField from './HotkeyField.svelte';
  import Popover from './Popover.svelte';

  let { hotkey, dockHotkey, onclose }: { hotkey: string; dockHotkey: string; onclose: () => void } = $props();

  const prefs: LanguagePref[] = ['system', 'en', 'es'];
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
  <HotkeyField label={t('settings.hotkey')} {hotkey} save={setHotkey} />
  <HotkeyField label={t('settings.dockHotkey')} hotkey={dockHotkey} save={setDockHotkey} />
</Popover>

<style>
  strong {
    padding: 2px 4px 6px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    font-weight: var(--zuno-font-weight-semibold);
  }
  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 4px;
    font-size: var(--zuno-font-size-caption);
  }
  select {
    min-width: 130px;
    padding: 4px 8px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: inherit;
    background: var(--zuno-color-card-solid);
    border: 1px solid var(--zuno-color-stroke-strong);
    border-radius: var(--zuno-radius-control);
  }
  select:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
</style>
