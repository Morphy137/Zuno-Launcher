<script lang="ts" module>
  export type SettingsPage = 'general' | 'personalization' | 'dock' | 'apps' | 'backup' | 'about';
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import {
    exportSettings,
    importSettings,
    openConfigFolder,
    openProjectPage,
    refreshCatalog,
    resetSettings,
    setDockHotkey,
    setDockOption,
    setDockSections,
    setHotkey,
    setLanguage,
    setSection,
    setStartWithWindows,
    setTheme,
    setUiScale,
    unhideApp,
    type HiddenStyle,
    type LanguagePref,
    type UiScale,
  } from '../lib/bridge';
  import type { GlyphName } from '../lib/icons';
  import { hub } from '../lib/hub.svelte';
  import { languagePref, languageTag, t } from '../lib/i18n.svelte';
  import { pop, shift, veil } from '../lib/motion';
  import { relativeTime } from '../lib/time';
  import AppIcon from './AppIcon.svelte';
  import Dropdown from './Dropdown.svelte';
  import Glyph from './Glyph.svelte';
  import HotkeyCard from './HotkeyCard.svelte';
  import SettingCard from './SettingCard.svelte';
  import ThemeCard from './ThemeCard.svelte';
  import Toggle from './Toggle.svelte';

  let { page = $bindable('general'), onclose }: { page?: SettingsPage; onclose: () => void } = $props();

  const pages: { id: SettingsPage; icon: GlyphName }[] = [
    { id: 'general', icon: 'settings' },
    { id: 'personalization', icon: 'palette' },
    { id: 'dock', icon: 'dock' },
    { id: 'apps', icon: 'apps' },
    { id: 'backup', icon: 'backup' },
    { id: 'about', icon: 'info' },
  ];
  const languages: LanguagePref[] = ['system', 'en', 'es'];
  const hiddenStyles: HiddenStyle[] = ['microNotch', 'hairline', 'invisible'];
  const uiScales: UiScale[] = [50, 75, 100, 125, 150];

  const data = $derived(hub());
  const settings = $derived(data.settings);
  const dock = $derived(settings.dock);

  /** Dock › Sections drill-in. */
  let sectionsOpen = $state(false);
  let confirmReset = $state(false);
  let startupFailed = $state(false);
  /** Backup result shown in the info bar instead of the last-export note. */
  let backupNotice = $state<{ text: string; error: boolean }>();
  let root = $state<HTMLElement>();
  let content = $state<HTMLElement>();

  const enabledSections = $derived(dock.sections.filter((s) => s.enabled));
  const sectionsSummary = $derived(
    dock.sections.length === 0 || enabledSections.length === 0
      ? t('settings.dock.sections.none')
      : enabledSections.map((s) => s.name).join(', '),
  );
  const backupInfo = $derived.by(() => {
    if (backupNotice) return backupNotice;
    const last = settings.lastExport;
    if (!last) return { text: t('settings.backup.info.never'), error: false };
    const date = new Intl.DateTimeFormat(languageTag(), { dateStyle: 'medium' }).format(new Date(last.at * 1000));
    return { text: t('settings.backup.info', { date, file: last.file }), error: false };
  });

  function go(next: SettingsPage) {
    page = next;
    sectionsOpen = false;
    backupNotice = undefined;
    startupFailed = false;
    content?.scrollTo(0, 0);
  }

  async function toggleStartup(enabled: boolean) {
    try {
      await setStartWithWindows(enabled);
      startupFailed = false;
    } catch {
      startupFailed = true;
    }
  }

  function toggleSection(id: string, enabled: boolean) {
    const ids = dock.sections.filter((s) => (s.id === id ? enabled : s.enabled)).map((s) => s.id);
    setDockSections(ids);
  }

  async function runExport() {
    try {
      const file = await exportSettings();
      // The info bar shows the new last export through the next hub push.
      if (file) backupNotice = undefined;
    } catch {
      backupNotice = { text: t('settings.backup.export.failed'), error: true };
    }
  }

  async function runImport() {
    try {
      const file = await importSettings();
      if (file) backupNotice = { text: t('settings.backup.imported', { file }), error: false };
    } catch (err) {
      backupNotice = {
        text: t(err === 'newer' ? 'settings.backup.import.newer' : 'settings.backup.import.invalid'),
        error: true,
      };
    }
  }

  async function runReset() {
    confirmReset = false;
    await resetSettings();
    backupNotice = { text: t('settings.backup.resetDone'), error: false };
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    e.preventDefault();
    if (confirmReset) confirmReset = false;
    else if (sectionsOpen) sectionsOpen = false;
    else onclose();
  }

  // Focus goes to the view itself, not a control, so opening never draws a focus ring; Tab then
  // starts at the back button.
  onMount(() => root?.focus({ preventScroll: true }));
</script>

<svelte:window {onkeydown} />

<div class="settings" inert={confirmReset} tabindex="-1" bind:this={root}>
  <nav aria-label={t('settings.title')} data-tauri-drag-region>
    <button class="head" data-nav title={t('settings.back')} aria-label={t('settings.back')} onclick={onclose}>
      <Glyph name="back" size={16} />
      <span>{t('settings.title')}</span>
    </button>
    <div class="gap"></div>
    {#each pages as item (item.id)}
      <button
        class="item"
        class:selected={page === item.id}
        aria-current={page === item.id ? 'page' : undefined}
        data-nav
        onclick={() => go(item.id)}
      >
        <span class="pill"></span>
        <Glyph name={item.icon} size={16} on={page === item.id} />
        <span>{t(`settings.nav.${item.id}`)}</span>
      </button>
    {/each}
    <span class="version">{t('settings.version', { version: settings.version })}</span>
  </nav>

  <div class="content" bind:this={content} data-tauri-drag-region>
    {#key `${page}:${sectionsOpen}`}
      <section class="page" in:shift={{ size: 'normal', ease: 'bounce', dy: 10 }} data-tauri-drag-region>
        {#if page === 'dock' && sectionsOpen}
          <h1 class="crumbs">
            <button class="crumb" data-nav title={t('settings.dock.sections.back')} onclick={() => (sectionsOpen = false)}>
              {t('settings.nav.dock')}
            </button>
            <span class="crumb-sep"><Glyph name="chevronRight" size={16} /></span>
            <span>{t('settings.dock.sections')}</span>
          </h1>
        {:else}
          <h1 data-tauri-drag-region>{t(`settings.nav.${page}`)}</h1>
        {/if}
        <div class="spacer"></div>

        {#if page === 'general'}
          <SettingCard icon="language" title={t('settings.language')} description={t('settings.language.desc')}>
            <Dropdown
              name={t('settings.language')}
              value={languagePref()}
              options={languages.map((l) => ({ value: l, label: t(`settings.language.${l}`) }))}
              onchange={(pref) => setLanguage(pref)}
            />
          </SettingCard>
          <SettingCard
            icon="power"
            title={t('settings.startup')}
            description={startupFailed ? t('settings.startup.error') : t('settings.startup.desc')}
            error={startupFailed}
          >
            <Toggle label name={t('settings.startup')} checked={settings.startWithWindows} onchange={toggleStartup} />
          </SettingCard>
          <HotkeyCard
            title={t('settings.hotkey.main')}
            description={t('settings.hotkey.main.desc')}
            hotkey={data.hotkey}
            save={setHotkey}
          />
          <HotkeyCard
            title={t('settings.hotkey.dock')}
            description={t('settings.hotkey.dock.desc')}
            hotkey={data.dockHotkey}
            save={setDockHotkey}
          />
        {:else if page === 'personalization'}
          <SettingCard icon="palette" title={t('settings.theme')} description={t('settings.theme.desc')}>
            <span class="summary">{t(`theme.${settings.theme}`)}</span>
          </SettingCard>
          <div class="themes" role="radiogroup" aria-label={t('settings.theme')}>
            {#each settings.themes as option (option.id)}
              <ThemeCard {option} selected={settings.theme === option.id} onselect={() => setTheme(option.id)} />
            {/each}
          </div>
          <div class="small-gap"></div>
          <SettingCard icon="textSize" title={t('settings.uiScale')} description={t('settings.uiScale.desc')}>
            <Dropdown
              name={t('settings.uiScale')}
              value={String(settings.uiScale)}
              options={uiScales.map((percent) => ({
                value: String(percent),
                label: t(percent === 100 ? 'settings.uiScale.default' : 'settings.uiScale.option', { percent }),
              }))}
              onchange={(percent) => setUiScale(Number(percent) as UiScale)}
            />
          </SettingCard>
        {:else if page === 'dock' && sectionsOpen}
          {#each dock.sections as section (section.id)}
            <SettingCard icon="apps" title={section.name}>
              <Toggle
                label
                name={section.name}
                checked={section.enabled}
                onchange={(on) => toggleSection(section.id, on)}
              />
            </SettingCard>
          {:else}
            <div class="info"><Glyph name="info" size={16} /><span>{t('settings.dock.sections.empty')}</span></div>
          {/each}
          {#if dock.sections.length > 0}
            <div class="small-gap"></div>
            <div class="info"><Glyph name="info" size={16} /><span>{t('settings.dock.sections.hint')}</span></div>
          {/if}
        {:else if page === 'dock'}
          <SettingCard icon="eyeOff" title={t('settings.dock.autoHide')} description={t('settings.dock.autoHide.desc')}>
            <Toggle
              label
              name={t('settings.dock.autoHide')}
              checked={dock.autoHide}
              onchange={(value) => setDockOption({ option: 'autoHide', value })}
            />
          </SettingCard>
          <SettingCard
            icon="dock"
            title={t('settings.dock.hiddenStyle')}
            description={t('settings.dock.hiddenStyle.desc')}
          >
            <Dropdown
              name={t('settings.dock.hiddenStyle')}
              value={dock.hiddenStyle}
              options={hiddenStyles.map((s) => ({ value: s, label: t(`settings.dock.hiddenStyle.${s}`) }))}
              onchange={(value) => setDockOption({ option: 'hiddenStyle', value })}
            />
          </SettingCard>
          <SettingCard
            icon="cursorHover"
            title={t('settings.dock.edgeReveal')}
            description={t('settings.dock.edgeReveal.desc')}
          >
            <Toggle
              label
              name={t('settings.dock.edgeReveal')}
              checked={dock.edgeReveal}
              onchange={(value) => setDockOption({ option: 'edgeReveal', value })}
            />
          </SettingCard>
          <SettingCard
            icon="fullScreen"
            title={t('settings.dock.fullscreen')}
            description={t('settings.dock.fullscreen.desc')}
          >
            <Toggle
              label
              name={t('settings.dock.fullscreen')}
              checked={dock.hideOnFullscreen}
              onchange={(value) => setDockOption({ option: 'hideOnFullscreen', value })}
            />
          </SettingCard>
          <SettingCard
            icon="apps"
            title={t('settings.dock.sections')}
            description={t('settings.dock.sections.desc')}
            onclick={() => (sectionsOpen = true)}
          >
            <span class="summary">{sectionsSummary}</span>
            <span class="chevron"><Glyph name="chevronRight" size={12} /></span>
          </SettingCard>
        {:else if page === 'apps'}
          <SettingCard
            icon="sync"
            title={t('settings.apps.refresh')}
            description={settings.catalogBusy
              ? t('settings.apps.refresh.busy')
              : t('settings.apps.refresh.desc', { time: relativeTime(settings.catalogScannedAt).toLowerCase() })}
          >
            <button class="action" data-nav disabled={settings.catalogBusy} onclick={() => refreshCatalog()}>
              {t('settings.apps.refresh.button')}
            </button>
          </SettingCard>
          <SettingCard icon="app" title={t('settings.apps.count')} description={t('settings.apps.count.desc')}>
            <span class="summary">{data.catalogReady ? data.apps.length + data.hidden.length : '…'}</span>
          </SettingCard>
          <SettingCard icon="dock" title={t('settings.apps.allApps')} description={t('settings.apps.allApps.desc')}>
            <Toggle
              label
              name={t('settings.apps.allApps')}
              checked={data.hub.allApps.visible}
              onchange={(visible) => setSection('allApps', { visible })}
            />
          </SettingCard>
          <div class="group" role="group" aria-label={t('settings.apps.hidden')}>
            <SettingCard icon="eyeOff" title={t('settings.apps.hidden')} description={t('settings.apps.hidden.desc')}>
              <span class="summary">{data.hidden.length}</span>
            </SettingCard>
            <ul class="hidden-list">
              {#each data.hidden as app (app.id)}
                <li class="hidden-row" out:shift={{ size: 'fast', ease: 'exit', dx: 12 }}>
                  <AppIcon kind="app" icon={app.icon} size={20} />
                  <span class="hidden-name">{app.name}</span>
                  <button class="action" data-nav onclick={() => unhideApp(app.id)}>
                    {t('settings.apps.hidden.unhide')}
                  </button>
                </li>
              {:else}
                <li class="hidden-row empty">{t('settings.apps.hidden.empty')}</li>
              {/each}
            </ul>
          </div>
        {:else if page === 'backup'}
          <SettingCard icon="export" title={t('settings.backup.export')} description={t('settings.backup.export.desc')}>
            <button class="action" data-nav onclick={runExport}>{t('settings.backup.export.button')}</button>
          </SettingCard>
          <SettingCard icon="import" title={t('settings.backup.import')} description={t('settings.backup.import.desc')}>
            <button class="action" data-nav onclick={runImport}>{t('settings.backup.import.button')}</button>
          </SettingCard>
          <SettingCard icon="reset" title={t('settings.backup.reset')} description={t('settings.backup.reset.desc')}>
            <button class="action danger" data-nav onclick={() => (confirmReset = true)}>
              {t('settings.backup.reset.button')}
            </button>
          </SettingCard>
          <div class="small-gap"></div>
          <div class="info" class:error={backupInfo.error} role="status">
            <Glyph name="info" size={16} />
            <span>{backupInfo.text}</span>
          </div>
        {:else}
          <SettingCard
            icon="info"
            title={t('settings.about.app')}
            description={t('settings.about.app.desc', { version: settings.version })}
          />
          <SettingCard icon="link" title={t('settings.about.project')} description={t('settings.about.project.desc')}>
            <button class="action" data-nav onclick={() => openProjectPage()}>{t('settings.about.project.button')}</button>
          </SettingCard>
          <SettingCard icon="folder" title={t('settings.about.folder')} description={t('settings.about.folder.desc')}>
            <button class="action" data-nav onclick={() => openConfigFolder()}>{t('settings.about.folder.button')}</button>
          </SettingCard>
          <SettingCard icon="palette" title={t('settings.about.credits')} description={t('settings.about.credits.desc')} />
        {/if}
      </section>
    {/key}
  </div>
</div>

{#if confirmReset}
  <div class="scrim" transition:veil={{ size: 'fast', ease: 'standard' }}>
    <div
      class="dialog"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="reset-title"
      aria-describedby="reset-body"
      in:pop={{ size: 'fast', ease: 'bounce', start: 0.92 }}
      out:pop={{ size: 'faster', ease: 'exit', start: 0.95 }}
    >
      <div class="dialog-body">
        <h2 id="reset-title">{t('settings.reset.title')}</h2>
        <p id="reset-body">{t('settings.reset.body')}</p>
      </div>
      <div class="dialog-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="action wide" autofocus onclick={() => (confirmReset = false)}>{t('settings.reset.cancel')}</button>
        <button class="action wide destructive" onclick={runReset}>{t('settings.reset.confirm')}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .settings {
    position: absolute;
    inset: 0;
    display: flex;
    outline: none;
  }
  nav {
    flex: none;
    width: 196px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 18px 10px 14px;
  }
  .head :global(.glyph) {
    color: var(--zuno-color-glyph);
  }
  .head {
    align-self: flex-start;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 8px;
    font: inherit;
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .head:hover {
    background: var(--zuno-color-subtle-hover);
  }
  .gap {
    flex: none;
    height: 10px;
  }
  .item {
    height: 34px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 10px 0 0;
    font: inherit;
    font-size: var(--zuno-font-size-control);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .item:hover {
    background: var(--zuno-color-subtle-hover);
  }
  .item :global(.glyph) {
    color: var(--zuno-color-glyph-muted);
  }
  .item.selected {
    font-weight: var(--zuno-font-weight-semibold);
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
  }
  .pill {
    flex: none;
    width: 3px;
    height: 16px;
    border-radius: 2px;
    background: transparent;
    transform: scaleY(0);
    transition:
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .selected .pill {
    background: var(--zuno-color-accent);
    box-shadow: var(--zuno-shadow-indicator);
    transform: none;
  }
  .version {
    margin-top: auto;
    padding: 0 8px;
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-tertiary);
  }
  .content {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 18px 24px 16px 8px;
  }
  .page {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  h1 {
    margin: 0;
    height: 27px;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--zuno-font-size-subtitle);
    font-weight: var(--zuno-font-weight-semibold);
    line-height: 27px;
  }
  .crumb {
    padding: 0;
    font: inherit;
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
  }
  .crumb:hover {
    color: var(--zuno-color-text-primary);
  }
  .crumb-sep {
    display: grid;
    color: var(--zuno-color-text-secondary);
  }
  .spacer {
    flex: none;
    height: 8px;
  }
  .small-gap {
    flex: none;
    height: 6px;
  }
  .summary {
    flex: none;
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
  }
  .chevron {
    flex: none;
    display: grid;
    color: var(--zuno-color-text-secondary);
  }
  .action {
    flex: none;
    height: 32px;
    box-sizing: border-box;
    padding: 0 14px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    white-space: nowrap;
    background: var(--zuno-color-card-solid);
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .action:hover:not(:disabled) {
    background: var(--zuno-color-popup);
    transform: translateY(-1px);
  }
  .action:active:not(:disabled) {
    transform: scale(0.95);
    color: var(--zuno-color-text-secondary);
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
    margin-top: 4px;
  }
  .action:disabled {
    color: var(--zuno-color-text-tertiary);
  }
  .action.danger {
    color: var(--zuno-color-danger);
  }
  /* A setting card with its list attached below (Settings › Apps › Hidden apps). */
  .group {
    display: flex;
    flex-direction: column;
  }
  .group > :global(:first-child) {
    border-bottom-left-radius: 0;
    border-bottom-right-radius: 0;
  }
  .hidden-list {
    margin: 0;
    padding: 4px 0;
    list-style: none;
    background: var(--zuno-color-card-subtle);
    border-radius: 0 0 var(--zuno-radius-control) var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
  }
  .hidden-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    padding: 4px 14px 4px 18px;
    font-size: var(--zuno-font-size-caption);
  }
  .hidden-row + .hidden-row {
    box-shadow: inset 0 1px 0 var(--zuno-color-stroke);
  }
  .hidden-row.empty {
    color: var(--zuno-color-text-secondary);
    font-size: var(--zuno-font-size-small);
  }
  .hidden-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .info {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    font-size: var(--zuno-font-size-small);
    line-height: 15px;
    color: var(--zuno-color-text-secondary);
    background: var(--zuno-color-card-subtle);
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
  }
  .info :global(svg) {
    color: var(--zuno-color-accent-glyph);
  }
  .info span {
    flex: 1;
    min-width: 0;
  }
  .info.error :global(svg) {
    color: var(--zuno-color-danger);
  }
  .head:focus-visible,
  .item:focus-visible,
  .crumb:focus-visible,
  .action:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .scrim {
    position: absolute;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: var(--zuno-color-scrim);
    border-radius: var(--zuno-radius-window);
  }
  .dialog {
    width: 340px;
    overflow: hidden;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 6px 18px var(--zuno-color-shadow-popup);
  }
  .dialog-body {
    padding: 20px 20px 16px;
  }
  h2 {
    margin: 0 0 8px;
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
  }
  p {
    margin: 0;
    font-size: var(--zuno-font-size-caption);
    line-height: 17px;
    color: var(--zuno-color-text-secondary);
  }
  .dialog-actions {
    display: flex;
    gap: 8px;
    padding: 16px 20px;
    background: var(--zuno-color-panel);
    box-shadow: inset 0 1px 0 var(--zuno-color-stroke);
  }
  .action.wide {
    flex: 1;
  }
  .action.destructive {
    color: var(--zuno-color-text-on-accent);
    background: var(--zuno-color-danger);
    box-shadow: none;
  }
  .action.destructive:hover {
    background: var(--zuno-color-danger);
    opacity: 0.9;
  }
</style>
