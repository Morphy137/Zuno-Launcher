<script lang="ts" module>
  export type SettingsPage = 'general' | 'personalization' | 'dock' | 'apps' | 'backup' | 'about';
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import {
    deleteTheme,
    duplicateTheme,
    exportSettings,
    exportTheme,
    importSettings,
    importTheme,
    openConfigFolder,
    openProjectPage,
    refreshCatalog,
    resetPersonalization,
    resetSettings,
    saveTheme,
    setAppearance,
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
    type Corners,
    type Density,
    type HiddenStyle,
    type TooltipStyle,
    type IconStyle,
    type LanguagePref,
    type MaterialPref,
    type MotionPref,
    type ThemeOption,
    type TileSize,
    type UiScale,
  } from '../lib/bridge';
  import type { GlyphName } from '../lib/icons';
  import { hub } from '../lib/hub.svelte';
  import { languagePref, languageTag, t } from '../lib/i18n.svelte';
  import { dim, pop, shift } from '../lib/motion';
  import { relativeTime } from '../lib/time';
  import AppIcon from './AppIcon.svelte';
  import ContextMenu, { type MenuEntry } from './ContextMenu.svelte';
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
  const tooltipStyles: TooltipStyle[] = ['drip', 'capsule', 'inline'];
  const uiScales: UiScale[] = [50, 75, 100, 125, 150];
  const materials: MaterialPref[] = ['theme', 'mica', 'micaAlt', 'acrylic', 'solid'];
  const cornerStyles: Corners[] = ['sharp', 'default', 'rounded'];
  const tileSizes: TileSize[] = ['small', 'medium', 'large'];
  const densities: Density[] = ['compact', 'comfortable'];
  const iconStyles: IconStyle[] = ['highlight', 'color', 'mono'];
  const motions: MotionPref[] = ['system', 'full', 'reduced', 'off'];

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

  // ---- Personalization ----
  const appearance = $derived(settings.appearance);
  const themeName = (option?: ThemeOption) => (option ? (option.name ?? t(`theme.${option.id}`)) : '');
  const currentTheme = $derived(settings.themes.find((o) => o.id === settings.theme));
  /** The accent on screen: the chosen one, or the theme's own. */
  const accent = $derived((appearance.accent ?? settings.themeAccent).toUpperCase());
  const customAccent = $derived(
    appearance.accent !== null && !settings.accentPresets.includes(appearance.accent.toUpperCase()),
  );
  /** The hex field while it is being edited. */
  let hexDraft = $state<string>();
  /** The transparency slider while it is dragged (it is saved on release). */
  let transparencyDraft = $state<number>();
  const transparency = $derived(transparencyDraft ?? appearance.transparency ?? 50);
  /** Nothing is behind a solid window, so transparency has no effect there. */
  const solidWindow = $derived(settings.windowMaterial === 'solid');
  let themeNotice = $state<{ text: string; error: boolean }>();
  let themeDialog = $state<{ kind: 'save' } | { kind: 'delete'; option: ThemeOption }>();
  let newThemeName = $state('');
  let themeMenu = $state<{ x: number; y: number; entries: MenuEntry[] }>();
  const dialogOpen = $derived(confirmReset || themeDialog !== undefined);

  function pickAccent(value: string | null) {
    hexDraft = undefined;
    setAppearance({ accent: value });
  }

  function commitHex() {
    const raw = (hexDraft ?? '').trim();
    hexDraft = undefined;
    const value = (raw.startsWith('#') ? raw : `#${raw}`).toUpperCase();
    if (/^#[0-9A-F]{6}$/.test(value) && value !== accent) setAppearance({ accent: value });
  }

  function commitTransparency() {
    if (transparencyDraft !== undefined) setAppearance({ transparency: transparencyDraft });
    transparencyDraft = undefined;
  }

  function openThemeMenu(option: ThemeOption, event: MouseEvent | KeyboardEvent, anchor: HTMLElement) {
    const rect = anchor.getBoundingClientRect();
    const at =
      event instanceof MouseEvent && event.type === 'contextmenu'
        ? { x: event.clientX, y: event.clientY }
        : { x: rect.left, y: rect.bottom + 4 };
    themeMenu = {
      ...at,
      entries: [
        { label: t('settings.theme.duplicate'), run: () => runTheme(() => duplicateTheme(option.id)) },
        { label: t('settings.theme.export'), run: () => runExportTheme(option) },
        { label: t('settings.theme.delete'), danger: true, separated: true, run: () => (themeDialog = { kind: 'delete', option }) },
      ],
    };
  }

  async function runTheme(action: () => Promise<unknown>, done?: string) {
    try {
      await action();
      themeNotice = done ? { text: done, error: false } : undefined;
    } catch {
      themeNotice = { text: t('settings.theme.notice.failed'), error: true };
    }
  }

  async function runExportTheme(option: ThemeOption) {
    try {
      const file = await exportTheme(option.id);
      if (file) themeNotice = { text: t('settings.theme.notice.exported', { file }), error: false };
    } catch {
      themeNotice = { text: t('settings.theme.notice.failed'), error: true };
    }
  }

  async function runImportTheme() {
    try {
      const name = await importTheme();
      if (name) themeNotice = { text: t('settings.theme.notice.imported', { name }), error: false };
    } catch (err) {
      themeNotice = {
        text: t(err === 'newer' ? 'settings.theme.notice.newer' : 'settings.theme.notice.invalid'),
        error: true,
      };
    }
  }

  function openSaveTheme() {
    newThemeName = '';
    themeDialog = { kind: 'save' };
  }

  function runSaveTheme() {
    const name = newThemeName.trim();
    if (!name) return;
    themeDialog = undefined;
    runTheme(() => saveTheme(name), t('settings.theme.notice.saved', { name }));
  }

  function runDeleteTheme(option: ThemeOption) {
    themeDialog = undefined;
    runTheme(() => deleteTheme(option.id));
  }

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
    themeNotice = undefined;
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
    else if (themeDialog) themeDialog = undefined;
    else if (sectionsOpen) sectionsOpen = false;
    else onclose();
  }

  // Focus goes to the view itself, not a control, so opening never draws a focus ring; Tab then
  // starts at the back button.
  onMount(() => root?.focus({ preventScroll: true }));
</script>


{#snippet personalization()}
  <SettingCard icon="palette" title={t('settings.theme')} description={t('settings.theme.desc')}>
    <span class="summary">{themeName(currentTheme)}</span>
  </SettingCard>
  <div class="themes" role="radiogroup" aria-label={t('settings.theme')}>
    {#each settings.themes as option (option.id)}
      <ThemeCard
        {option}
        selected={settings.theme === option.id}
        onselect={() => setTheme(option.id)}
        onmenu={option.name ? (e, anchor) => openThemeMenu(option, e, anchor) : undefined}
      />
    {/each}
  </div>

  <h2 class="group-title">{t('settings.personalization.themes')}</h2>
  <SettingCard icon="save" title={t('settings.theme.save')} description={t('settings.theme.save.desc')}>
    <button class="action" data-nav onclick={openSaveTheme}>{t('settings.theme.save.button')}</button>
  </SettingCard>
  <SettingCard icon="import" title={t('settings.theme.import')} description={t('settings.theme.import.desc')}>
    <button class="action" data-nav onclick={runImportTheme}>{t('settings.theme.import.button')}</button>
  </SettingCard>
  {#if themeNotice}
    <div class="small-gap"></div>
    <div class="info" class:error={themeNotice.error} role="status">
      <Glyph name="info" size={16} />
      <span>{themeNotice.text}</span>
    </div>
  {/if}

  <h2 class="group-title">{t('settings.personalization.colors')}</h2>
  <div class="group">
    <SettingCard icon="pipette" title={t('settings.accent')} description={t('settings.accent.desc')}>
      <span class="swatch current" style:--swatch={accent} aria-hidden="true"></span>
    </SettingCard>
    <div class="attached swatches" role="radiogroup" aria-label={t('settings.accent')}>
      <button
        class="swatch theme"
        role="radio"
        aria-checked={appearance.accent === null}
        data-nav
        style:--swatch={settings.themeAccent}
        title={t('settings.accent.theme')}
        aria-label={t('settings.accent.theme')}
        onclick={() => pickAccent(null)}
      ></button>
      <span class="swatch-sep" aria-hidden="true"></span>
      {#each settings.accentPresets as preset (preset)}
        <button
          class="swatch"
          role="radio"
          aria-checked={appearance.accent?.toUpperCase() === preset}
          data-nav
          style:--swatch={preset}
          title={preset}
          aria-label={t('settings.accent.preset', { color: preset })}
          onclick={() => pickAccent(preset)}
        ></button>
      {/each}
      <span class="swatch-sep" aria-hidden="true"></span>
      <label class="swatch custom" class:checked={customAccent} title={t('settings.accent.custom')}>
        <input
          type="color"
          aria-label={t('settings.accent.custom')}
          value={accent.toLowerCase()}
          onchange={(e) => pickAccent(e.currentTarget.value.toUpperCase())}
        />
        <Glyph name="plus" size={14} />
      </label>
      <input
        class="hex"
        spellcheck="false"
        maxlength="7"
        aria-label={t('settings.accent.hex')}
        title={t('settings.accent.hex')}
        value={hexDraft ?? accent}
        oninput={(e) => (hexDraft = e.currentTarget.value)}
        onkeydown={(e) => e.key === 'Enter' && commitHex()}
        onblur={commitHex}
      />
    </div>
  </div>

  <h2 class="group-title">{t('settings.personalization.material')}</h2>
  <SettingCard icon="layers" title={t('settings.material')} description={t('settings.material.desc')}>
    <Dropdown
      name={t('settings.material')}
      value={appearance.material}
      options={materials.map((m) => ({ value: m, label: t(`settings.material.${m}`) }))}
      onchange={(material) => setAppearance({ material })}
    />
  </SettingCard>
  <SettingCard
    icon="eye"
    title={t('settings.transparency')}
    description={t(solidWindow ? 'settings.transparency.solid' : 'settings.transparency.desc')}
  >
    <span class="summary">
      {appearance.transparency === null && transparencyDraft === undefined
        ? t('settings.transparency.default')
        : t('settings.transparency.value', { percent: transparency })}
    </span>
    <input
      class="slider"
      type="range"
      min="0"
      max="100"
      step="5"
      value={transparency}
      disabled={solidWindow}
      style:--fill="{transparency}%"
      aria-label={t('settings.transparency')}
      oninput={(e) => (transparencyDraft = Number(e.currentTarget.value))}
      onchange={commitTransparency}
    />
  </SettingCard>

  <h2 class="group-title">{t('settings.personalization.shape')}</h2>
  <SettingCard icon="corners" title={t('settings.corners')} description={t('settings.corners.desc')}>
    <Dropdown
      name={t('settings.corners')}
      value={appearance.corners}
      options={cornerStyles.map((c) => ({ value: c, label: t(`settings.corners.${c}`) }))}
      onchange={(corners) => setAppearance({ corners })}
    />
  </SettingCard>

  <h2 class="group-title">{t('settings.personalization.layout')}</h2>
  <SettingCard icon="tiles" title={t('settings.tileSize')} description={t('settings.tileSize.desc')}>
    <Dropdown
      name={t('settings.tileSize')}
      value={appearance.tileSize}
      options={tileSizes.map((size) => ({ value: size, label: t(`settings.tileSize.${size}`) }))}
      onchange={(tileSize) => setAppearance({ tileSize })}
    />
  </SettingCard>
  <SettingCard icon="text" title={t('settings.labels')} description={t('settings.labels.desc')}>
    <Toggle label name={t('settings.labels')} checked={appearance.labels} onchange={(labels) => setAppearance({ labels })} />
  </SettingCard>
  <SettingCard icon="density" title={t('settings.density')} description={t('settings.density.desc')}>
    <Dropdown
      name={t('settings.density')}
      value={appearance.density}
      options={densities.map((d) => ({ value: d, label: t(`settings.density.${d}`) }))}
      onchange={(density) => setAppearance({ density })}
    />
  </SettingCard>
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

  <h2 class="group-title">{t('settings.personalization.icons')}</h2>
  <SettingCard icon="sparkle" title={t('settings.icons')} description={t('settings.icons.desc')}>
    <Dropdown
      name={t('settings.icons')}
      value={appearance.icons}
      options={iconStyles.map((i) => ({ value: i, label: t(`settings.icons.${i}`) }))}
      onchange={(icons) => setAppearance({ icons })}
    />
  </SettingCard>

  <h2 class="group-title">{t('settings.personalization.motion')}</h2>
  <SettingCard icon="motion" title={t('settings.motion')} description={t('settings.motion.desc')}>
    <Dropdown
      name={t('settings.motion')}
      value={appearance.motion}
      options={motions.map((m) => ({ value: m, label: t(`settings.motion.${m}`) }))}
      onchange={(motion) => setAppearance({ motion })}
    />
  </SettingCard>

  <div class="section-gap"></div>
  <SettingCard
    icon="reset"
    title={t('settings.personalization.reset')}
    description={t('settings.personalization.reset.desc')}
  >
    <button class="action danger" data-nav onclick={() => resetPersonalization()}>
      {t('settings.personalization.reset.button')}
    </button>
  </SettingCard>
{/snippet}

<svelte:window {onkeydown} />

<div class="settings" inert={dialogOpen} tabindex="-1" bind:this={root}>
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
          {@render personalization()}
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
          <SettingCard icon="text" title={t('settings.dock.tooltip')} description={t('settings.dock.tooltip.desc')}>
            <Dropdown
              name={t('settings.dock.tooltip')}
              value={dock.tooltipStyle}
              options={tooltipStyles.map((s) => ({ value: s, label: t(`settings.dock.tooltip.${s}`) }))}
              onchange={(value) => setDockOption({ option: 'tooltipStyle', value })}
            />
          </SettingCard>
          <SettingCard icon="layers" title={t('settings.dock.richCard')} description={t('settings.dock.richCard.desc')}>
            <Toggle
              label
              name={t('settings.dock.richCard')}
              checked={dock.richCard}
              onchange={(value) => setDockOption({ option: 'richCard', value })}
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
  <div class="scrim" transition:dim={{ size: 'fast', ease: 'standard', blur: 3 }}>
    <div
      class="dialog"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="reset-title"
      aria-describedby="reset-body"
      in:pop={{ size: 'fast', ease: 'enter', start: 0.94 }}
      out:pop={{ size: 'faster', ease: 'exit', start: 0.96 }}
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

{#if themeMenu}
  <ContextMenu x={themeMenu.x} y={themeMenu.y} entries={themeMenu.entries} onclose={() => (themeMenu = undefined)} />
{/if}

{#if themeDialog}
  <div class="scrim" transition:dim={{ size: 'fast', ease: 'standard', blur: 3 }}>
    <div
      class="dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="theme-dialog-title"
      in:pop={{ size: 'fast', ease: 'enter', start: 0.94 }}
      out:pop={{ size: 'faster', ease: 'exit', start: 0.96 }}
    >
      {#if themeDialog.kind === 'save'}
        <form
          onsubmit={(e) => {
            e.preventDefault();
            runSaveTheme();
          }}
        >
          <div class="dialog-body">
            <h2 id="theme-dialog-title">{t('settings.theme.saveDialog.title')}</h2>
            <p>{t('settings.theme.saveDialog.body')}</p>
            <!-- svelte-ignore a11y_autofocus -->
            <input
              class="field"
              autofocus
              maxlength="40"
              spellcheck="false"
              aria-label={t('settings.theme.saveDialog.label')}
              placeholder={t('settings.theme.saveDialog.placeholder')}
              bind:value={newThemeName}
            />
          </div>
          <div class="dialog-actions">
            <button type="button" class="action wide" onclick={() => (themeDialog = undefined)}>
              {t('settings.theme.saveDialog.cancel')}
            </button>
            <button type="submit" class="action wide primary" disabled={!newThemeName.trim()}>
              {t('settings.theme.saveDialog.save')}
            </button>
          </div>
        </form>
      {:else}
        {@const option = themeDialog.option}
        <div class="dialog-body">
          <h2 id="theme-dialog-title">{t('settings.theme.deleteDialog.title', { name: themeName(option) })}</h2>
          <p>{t('settings.theme.deleteDialog.body')}</p>
        </div>
        <div class="dialog-actions">
          <!-- svelte-ignore a11y_autofocus -->
          <button class="action wide" autofocus onclick={() => (themeDialog = undefined)}>
            {t('settings.reset.cancel')}
          </button>
          <button class="action wide destructive" onclick={() => runDeleteTheme(option)}>
            {t('settings.theme.deleteDialog.confirm')}
          </button>
        </div>
      {/if}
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
    backdrop-filter: blur(3px);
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
  .action.primary {
    color: var(--zuno-color-text-on-accent);
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    box-shadow: none;
  }
  .action.primary:hover:not(:disabled) {
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    opacity: 0.92;
  }
  .action.primary:disabled {
    opacity: 0.5;
    color: var(--zuno-color-text-on-accent);
  }
  .field {
    width: 100%;
    height: 32px;
    box-sizing: border-box;
    margin-top: 14px;
    padding: 0 10px;
    font: inherit;
    font-size: var(--zuno-font-size-control);
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-card-solid);
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-field);
    outline: none;
  }
  .field:focus {
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      inset 0 -2px 0 var(--zuno-color-accent);
  }
  /* Personalization: group headings, accent swatches, transparency slider. */
  .group-title {
    margin: 14px 0 4px;
    padding: 0 2px;
    font-size: var(--zuno-font-size-control);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .section-gap {
    flex: none;
    height: 14px;
  }
  .attached {
    background: var(--zuno-color-card-subtle);
    border-radius: 0 0 var(--zuno-radius-control) var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 12px 14px 12px 48px;
  }
  .swatch {
    flex: none;
    width: 24px;
    height: 24px;
    box-sizing: border-box;
    padding: 0;
    background: var(--swatch);
    border: 0;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke-strong);
    transition:
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  button.swatch:hover,
  .swatch.custom:hover {
    transform: scale(1.1);
  }
  .swatch[aria-checked='true'],
  .swatch.custom.checked {
    box-shadow:
      0 0 0 2px var(--zuno-color-card-solid),
      0 0 0 4px var(--zuno-color-text-primary);
  }
  .swatch.current {
    width: 20px;
    height: 20px;
  }
  /* "Theme default": the theme's accent with a diagonal mark. */
  .swatch.theme {
    background: linear-gradient(135deg, var(--swatch) 0 46%, var(--zuno-color-card-solid) 46% 54%, var(--swatch) 54%);
  }
  .swatch.custom {
    position: relative;
    display: grid;
    place-items: center;
    color: var(--zuno-color-glyph);
    background: conic-gradient(#e5583e, #d98a0b, #2e9e5b, #0e9f9a, #2f6beb, #7b5cf0, #d9367a, #e5583e);
  }
  .swatch.custom :global(.glyph) {
    padding: 2px;
    color: #fff;
    filter: drop-shadow(0 0 1px #0008);
  }
  .swatch.custom input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: default;
  }
  .swatch-sep {
    width: 1px;
    height: 18px;
    background: var(--zuno-color-stroke-strong);
  }
  .hex {
    width: 84px;
    height: 28px;
    box-sizing: border-box;
    margin-left: auto;
    padding: 0 8px;
    font: inherit;
    font-family: Consolas, var(--zuno-font-family);
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-card-solid);
    border: 0;
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-field);
    outline: none;
  }
  .hex:focus {
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      inset 0 -2px 0 var(--zuno-color-accent);
  }
  .slider {
    flex: none;
    width: 140px;
    height: 20px;
    margin: 0;
    appearance: none;
    background: transparent;
  }
  .slider::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--zuno-color-accent) var(--fill), var(--zuno-color-track) var(--fill));
  }
  .slider::-webkit-slider-thumb {
    appearance: none;
    width: 18px;
    height: 18px;
    margin-top: -7px;
    border-radius: 50%;
    background: var(--zuno-color-card-solid);
    box-shadow:
      inset 0 0 0 5px var(--zuno-color-accent),
      0 1px 3px var(--zuno-color-shadow);
    transition: box-shadow var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .slider:hover:not(:disabled)::-webkit-slider-thumb {
    box-shadow:
      inset 0 0 0 4px var(--zuno-color-accent),
      0 1px 3px var(--zuno-color-shadow);
  }
  .slider:disabled {
    opacity: 0.45;
  }
  .swatch:focus-visible,
  .swatch.custom:focus-within,
  .slider:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 2px;
  }
  .action.destructive:hover {
    background: var(--zuno-color-danger);
    opacity: 0.9;
  }
</style>
