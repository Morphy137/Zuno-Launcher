<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { setDockOption, setLanguage, setStartWithWindows, type LanguagePref } from '../lib/bridge';
  import { hub } from '../lib/hub.svelte';
  import { languagePref, t } from '../lib/i18n.svelte';
  import { flyout, shift } from '../lib/motion';
  import Glyph from './Glyph.svelte';
  import Toggle from './Toggle.svelte';

  // v8 SC: the gear's quick flyout (300 px, above the gear). "Language ›" swaps the rows for the
  // language list; "All settings ›" opens the in-window settings view.
  let { onclose, onall }: { onclose: () => void; onall: () => void } = $props();

  const languages: LanguagePref[] = ['system', 'en', 'es'];
  const settings = $derived(hub().settings);

  let panel = $state<HTMLDivElement>();
  let languageList = $state(false);

  // The panel takes focus (no ring); arrow keys then move between rows.
  async function focusPanel() {
    await tick();
    panel?.focus({ preventScroll: true });
  }

  async function showLanguages(open: boolean) {
    languageList = open;
    await focusPanel();
  }

  function pick(pref: LanguagePref) {
    setLanguage(pref);
    showLanguages(false);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (languageList) showLanguages(false);
      else onclose();
      return;
    }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      e.stopPropagation();
      const rows = [...(panel?.querySelectorAll<HTMLElement>('button') ?? [])];
      const at = rows.indexOf(document.activeElement as HTMLElement);
      const next = at < 0 ? (e.key === 'ArrowDown' ? 0 : rows.length - 1) : at + (e.key === 'ArrowDown' ? 1 : -1);
      rows[(next + rows.length) % rows.length]?.focus();
    }
  }

  onMount(focusPanel);
</script>

<svelte:window
  onpointerdown={(e) => panel && !panel.contains(e.target as Node) && onclose()}
  onkeydowncapture={(e) => e.key === 'Escape' && onkeydown(e)}
  onblur={onclose}
/>

<div
  bind:this={panel}
  class="flyout"
  role="dialog"
  aria-label={t('quick.title')}
  tabindex="-1"
  onkeydowncapture={onkeydown}
  in:flyout={{ size: 'fast', ease: 'enter', from: 'bottom' }}
  out:flyout={{ size: 'faster', ease: 'exit', from: 'bottom' }}
>
  {#key languageList}
    <div class="rows" in:shift={{ size: 'fast', ease: 'bounce', dx: languageList ? 14 : -14 }}>
      {#if languageList}
        <button class="row" onclick={() => showLanguages(false)}>
          <Glyph name="chevronLeft" size={16} />
          <span class="label">{t('quick.language')}</span>
        </button>
        <div class="rule"></div>
        {#each languages as pref (pref)}
          <button class="row" role="menuitemradio" aria-checked={languagePref() === pref} onclick={() => pick(pref)}>
            <span class="check">{#if languagePref() === pref}<Glyph name="check" size={16} />{/if}</span>
            <span class="label">{t(`settings.language.${pref}`)}</span>
          </button>
        {/each}
      {:else}
        <button
          class="row hover-toggle"
          role="switch"
          aria-checked={settings.startWithWindows}
          onclick={() => setStartWithWindows(!settings.startWithWindows).catch(() => {})}
        >
          <Glyph name="power" size={16} on={settings.startWithWindows} />
          <span class="label">{t('quick.startup')}</span>
          <Toggle checked={settings.startWithWindows} name={t('quick.startup')} interactive={false} />
        </button>
        <button
          class="row hover-toggle"
          role="switch"
          aria-checked={settings.dock.autoHide}
          onclick={() => setDockOption({ option: 'autoHide', value: !settings.dock.autoHide })}
        >
          <Glyph name="eyeOff" size={16} on={settings.dock.autoHide} />
          <span class="label">{t('quick.autoHide')}</span>
          <Toggle checked={settings.dock.autoHide} name={t('quick.autoHide')} interactive={false} />
        </button>
        <button class="row" aria-haspopup="menu" onclick={() => showLanguages(true)}>
          <Glyph name="language" size={16} />
          <span class="label">{t('quick.language')}</span>
          <span class="value">{t(`settings.language.${languagePref()}`)}</span>
          <span class="chevron"><Glyph name="chevronRight" size={12} /></span>
        </button>
        <div class="rule"></div>
        <button class="row" onclick={onall}>
          <Glyph name="settings" size={16} />
          <span class="label">{t('quick.all')}</span>
          <span class="chevron"><Glyph name="chevronRight" size={12} /></span>
        </button>
      {/if}
    </div>
  {/key}
</div>

<style>
  .flyout {
    position: absolute;
    right: 25px;
    bottom: 50px;
    z-index: 15;
    width: 300px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 8px 16px var(--zuno-color-shadow-flyout);
    transform-origin: bottom right;
    outline: none;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row {
    flex: none;
    height: 40px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 10px;
    font: inherit;
    font-size: var(--zuno-font-size-control);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    outline: none;
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .row > :global(.glyph) {
    color: var(--zuno-color-glyph);
  }
  .row:hover,
  .row:focus-visible {
    background: var(--zuno-color-subtle);
    transform: translateX(2px);
  }
  .row:active {
    background: var(--zuno-color-subtle-pressed);
    transform: scale(0.98);
  }
  .row:focus-visible {
    box-shadow: inset 0 0 0 2px var(--zuno-color-accent);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .value {
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    white-space: nowrap;
  }
  .chevron {
    display: grid;
    color: var(--zuno-color-text-secondary);
  }
  .check {
    width: 16px;
    display: grid;
    color: var(--zuno-color-accent);
  }
  .rule {
    flex: none;
    height: 1px;
    background: var(--zuno-color-stroke);
  }
</style>
