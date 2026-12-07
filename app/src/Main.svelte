<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    addPath,
    addToSet,
    arrangeSet,
    createSet,
    deleteSet,
    hideMain,
    launchItem,
    onMainClosing,
    pinItem,
    reportPaint,
    setSection,
    setSettingsOpen,
    unpinItem,
    type ItemView,
    type SectionId,
  } from './lib/bridge';
  import { hub } from './lib/hub.svelte';
  import { t } from './lib/i18n.svelte';
  import { duration, shift } from './lib/motion';
  import { arrowDirections, moveFocus } from './lib/nav';
  import { relativeTime } from './lib/time';
  import AppIcon from './components/AppIcon.svelte';
  import ContextMenu, { type MenuEntry } from './components/ContextMenu.svelte';
  import Glyph from './components/Glyph.svelte';
  import Section from './components/Section.svelte';
  import SectionMenu from './components/SectionMenu.svelte';
  import SetDialog from './components/SetDialog.svelte';
  import SetTile from './components/SetTile.svelte';
  import QuickSettings from './components/QuickSettings.svelte';
  import SettingsView, { type SettingsPage } from './components/SettingsView.svelte';
  import Tile from './components/Tile.svelte';
  import WidgetsPanel from './components/WidgetsPanel.svelte';

  let search = $state<HTMLInputElement>();
  let query = $state('');
  let openSetId = $state<string>();
  let renameNewSet = $state(false);
  let menu = $state<{ x: number; y: number; entries: MenuEntry[] }>();
  let popover = $state<'sections' | 'settings'>();
  let notice = $state('');
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  let view = $state<'home' | 'apps'>('home');
  // The All apps list is only in the DOM while it is shown or sliding away.
  let appsMounted = $state(false);
  let unmountTimer: ReturnType<typeof setTimeout> | undefined;
  let entering = $state(false);
  let closing = $state(false);
  // The settings view (v8 SA) replaces the hub content inside the same window.
  let settingsOpen = $state(false);
  let settingsPage = $state<SettingsPage>('general');

  const data = $derived(hub());
  const config = $derived(data.hub);
  const openSet = $derived(data.sets.find((s) => s.id === openSetId));
  const widgets = $derived(config.widgets);
  const railOnly = $derived(widgets.visible && widgets.collapsed);
  // Right-hand area of the window that overlays leave clear: divider plus panel or rail.
  const widgetsWidth = $derived(!widgets.visible ? 0 : widgets.collapsed ? 57 : 280);
  // The left column has the width the final window leaves it (860 / 660 / 580 px windows), so it
  // never reflows while the window width animates.
  const leftWidth = $derived((!widgets.visible ? 580 : widgets.collapsed ? 660 : 860) - widgetsWidth);
  const pinnedIds = $derived(
    new Set(data.pinned.flatMap((p) => (p.type === 'item' ? [p.item.id] : []))),
  );
  const needle = $derived(query.trim().toLowerCase());
  const searching = $derived(needle !== '');

  type Result =
    | { type: 'set'; setId: string; name: string; count: number; preview: ItemView[] }
    | { type: 'item'; item: ItemView };

  // One flat list: matching sets, matching pinned folders/scripts/apps, then the rest of the catalog.
  const results = $derived.by<Result[]>(() => {
    if (!searching) return [];
    const matches = (name: string) => name.toLowerCase().includes(needle);
    const out: Result[] = [];
    const seen = new Set<string>();
    for (const p of data.pinned) {
      if (p.type === 'set' ? matches(p.name) : matches(p.item.name)) {
        out.push(p);
        if (p.type === 'item') seen.add(p.item.id);
      }
    }
    for (const app of data.apps) {
      if (!seen.has(app.id) && matches(app.name)) {
        out.push({ type: 'item', item: { id: app.id, name: app.name, kind: 'app', icon: app.icon, missing: false } });
      }
    }
    return out;
  });

  function showNotice(message: string) {
    notice = message;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = ''), 4000);
  }

  async function open(item: ItemView) {
    try {
      await launchItem(item.id);
    } catch {
      showNotice(t('error.launch', { name: item.name }));
    }
  }

  function anchorPoint(event: MouseEvent | KeyboardEvent, anchor: HTMLElement) {
    const rect = anchor.getBoundingClientRect();
    return event instanceof MouseEvent
      ? { x: event.clientX, y: event.clientY }
      : { x: rect.left + 8, y: rect.bottom - 8 };
  }

  function itemMenu(item: ItemView, event: MouseEvent | KeyboardEvent, anchor: HTMLElement) {
    const pinned = pinnedIds.has(item.id);
    const entries: MenuEntry[] = [
      { label: t('menu.open'), run: () => open(item) },
      pinned
        ? { label: t('menu.unpin'), run: () => unpinItem(item.id) }
        : { label: t('menu.pin'), run: () => pinItem(item.id) },
    ];
    data.sets.forEach((set, i) =>
      entries.push({ label: t('menu.addToSet', { name: set.name }), run: () => addToSet(set.id, item.id), separated: i === 0 }),
    );
    entries.push({
      label: t('menu.addToNewSet'),
      separated: data.sets.length === 0,
      run: async () => addToSet(await createSet(), item.id),
    });
    menu = { ...anchorPoint(event, anchor), entries };
  }

  function setMenu(setId: string, event: MouseEvent | KeyboardEvent, anchor: HTMLElement) {
    menu = {
      ...anchorPoint(event, anchor),
      entries: [
        { label: t('menu.open'), run: () => (openSetId = setId) },
        { label: t('menu.deleteSet'), danger: true, separated: true, run: () => deleteSet(setId) },
      ],
    };
  }

  async function create(what: 'set' | 'folder' | 'script') {
    popover = undefined;
    if (what === 'set') {
      renameNewSet = true;
      openSetId = await createSet();
    } else {
      addPath(what, { to: 'pinned' });
    }
  }

  async function openAllApps() {
    clearTimeout(unmountTimer);
    appsMounted = true;
    await tick();
    // Wait one frame so the layer starts from its off-screen state and the slide plays.
    requestAnimationFrame(() => (view = 'apps'));
  }

  function closeAllApps() {
    view = 'home';
    clearTimeout(unmountTimer);
    unmountTimer = setTimeout(() => (appsMounted = false), duration('normal') + 60);
  }

  function toggleWidgets() {
    setSection('widgets', widgets.visible ? { visible: false } : { visible: true, collapsed: false });
  }

  function openSettings(page: SettingsPage = 'general') {
    popover = undefined;
    settingsPage = page;
    settingsOpen = true;
    setSettingsOpen(true);
  }

  function closeSettings() {
    settingsOpen = false;
    setSettingsOpen(false);
    search?.focus();
  }

  function resetView() {
    closing = false;
    settingsOpen = false;
    query = '';
    openSetId = undefined;
    renameNewSet = false;
    menu = undefined;
    popover = undefined;
    view = 'home';
    appsMounted = false;
  }

  function onkeydown(e: KeyboardEvent) {
    // The settings view handles its own keys.
    if (settingsOpen) return;
    if (e.key === 'Escape') {
      // Overlays (set, popovers, menu) own Esc while open; whichever listener runs first, the
      // event is either already defaultPrevented or an overlay is still registered here.
      if (e.defaultPrevented || openSetId || menu || popover) return;
      e.preventDefault();
      if (searching) query = '';
      else if (view === 'apps') closeAllApps();
      else hideMain();
      return;
    }
    if (openSetId || menu || popover) return;
    const target = e.target as HTMLElement;
    const typing = target instanceof HTMLInputElement || target instanceof HTMLSelectElement;
    const direction = arrowDirections[e.key];
    if (direction && (!typing || (target === search && direction === 'down'))) {
      if (moveFocus(document.body, direction)) e.preventDefault();
    } else if (e.key === 'Enter' && target === search && results[0]) {
      const first = results[0];
      if (first.type === 'set') openSetId = first.setId;
      else open(first.item);
    } else if (!typing && e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) {
      search?.focus();
    }
  }

  // Typing in the search box leaves the All apps list: results always show on the home layer.
  $effect(() => {
    if (searching && view === 'apps') closeAllApps();
  });

  onMount(() => {
    search?.focus();
    // First paint after load (cold) and after every show (warm), for the performance budget.
    const reportAfterPaint = (kind: 'cold' | 'warm') =>
      requestAnimationFrame(() => requestAnimationFrame(() => reportPaint(kind)));
    reportAfterPaint('cold');
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') resetView();
      else {
        closing = false;
        entering = true;
        search?.focus();
        reportAfterPaint('warm');
      }
    };
    const unlistenClosing = onMainClosing(() => {
      entering = false;
      closing = true;
    });
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      document.removeEventListener('visibilitychange', onVisibility);
      unlistenClosing.then((u) => u());
    };
  });
</script>

<svelte:window {onkeydown} />

<div class="window" class:entering class:closing onanimationend={(e) => e.target === e.currentTarget && (entering = false)}>
  <!-- Drag from the top edge (above every layer) and from the empty header areas. -->
  <div class="drag" data-tauri-drag-region></div>

  <div class="hub" class:away={settingsOpen} inert={settingsOpen}>
  <div class="left" style:width="{leftWidth}px" data-tauri-drag-region>
    <div class="bar" data-tauri-drag-region>
      <label class="search">
        <Glyph name="search" size={16} />
        <input
          bind:this={search}
          bind:value={query}
          data-nav
          type="text"
          placeholder={t('search.placeholder')}
          aria-label={t('search.placeholder')}
          autocomplete="off"
          spellcheck="false"
        />
      </label>
      {#if !railOnly}
        <button
          class="square"
          class:on={widgets.visible}
          aria-pressed={widgets.visible}
          title={t(widgets.visible ? 'widgets.hide' : 'widgets.show')}
          aria-label={t(widgets.visible ? 'widgets.hide' : 'widgets.show')}
          data-nav
          onclick={toggleWidgets}
        >
          <Glyph name="panel" size={16} on={widgets.visible} />
        </button>
      {/if}
      <button
        class="square"
        class:on={popover === 'sections'}
        title={t('header.more')}
        aria-label={t('header.more')}
        aria-haspopup="menu"
        data-nav
        onpointerdown={(e) => popover === 'sections' && e.stopPropagation()}
        onclick={() => (popover = popover === 'sections' ? undefined : 'sections')}
      >
        <Glyph name="more" size={16} on={popover === 'sections'} />
      </button>
    </div>

    <div class="views">
      <div class="layer home" class:away={view === 'apps'} inert={view === 'apps'}>
        <div class="content">
          {#if searching}
            {#if results.length === 0}
              <p class="empty center">{t('search.empty', { query: query.trim() })}</p>
            {:else}
              <div class="grid">
                {#each results as result (result.type === 'set' ? `set:${result.setId}` : result.item.id)}
                  {#if result.type === 'set'}
                    <SetTile
                      name={result.name}
                      preview={result.preview}
                      onopen={() => (openSetId = result.setId)}
                      oncontext={(e, a) => setMenu(result.setId, e, a)}
                    />
                  {:else}
                    <Tile item={result.item} onopen={() => open(result.item)} oncontext={(e, a) => itemMenu(result.item, e, a)} />
                  {/if}
                {/each}
              </div>
            {/if}
          {:else}
            {#if config.runningSets.visible}
              {#each data.runningSets as running (running.setId)}
                <div class="strip" role="status">
                  <span class="dot live"></span>
                  <span class="strip-name">{t('running.strip.name', { name: running.name })}</span>
                  <span class="strip-count">{t('running.strip.count', { open: running.open, total: running.total })}</span>
                  <button class="link accent" data-nav onclick={() => arrangeSet(running.setId)}>
                    {t('running.strip.arrange')}
                  </button>
                </div>
              {:else}
                <div class="strip" role="status">
                  <span class="dot"></span>
                  <span>{t('running.strip.empty')}</span>
                </div>
              {/each}
            {/if}
            {#if config.pinned.visible}
              <Section
                title={t('section.pinned')}
                collapsed={config.pinned.collapsed}
                ontoggle={() => setSection('pinned', { collapsed: !config.pinned.collapsed })}
              >
                {#snippet aside()}
                  <button class="link" data-nav onclick={openAllApps}>{t('section.allApps.link')}</button>
                {/snippet}
                {#if data.pinned.length === 0}
                  <p class="empty">{t('pinned.empty')}</p>
                {:else}
                  <div class="grid">
                    {#each data.pinned as pin (pin.type === 'set' ? `set:${pin.setId}` : pin.item.id)}
                      {#if pin.type === 'set'}
                        <SetTile
                          name={pin.name}
                          preview={pin.preview}
                          onopen={() => (openSetId = pin.setId)}
                          oncontext={(e, a) => setMenu(pin.setId, e, a)}
                        />
                      {:else}
                        <Tile item={pin.item} onopen={() => open(pin.item)} oncontext={(e, a) => itemMenu(pin.item, e, a)} />
                      {/if}
                    {/each}
                  </div>
                {/if}
              </Section>
            {/if}
            {#if config.recent.visible}
              <Section
                title={t('section.recent')}
                collapsed={config.recent.collapsed}
                hint={data.recent.length > 0 ? t('section.items', { count: data.recent.length }) : ''}
                ontoggle={() => setSection('recent', { collapsed: !config.recent.collapsed })}
              >
                {#if data.recent.length === 0}
                  <p class="empty">{t('recent.empty')}</p>
                {:else}
                  <ul class="rows tight">
                    {#each data.recent as item (item.id)}
                      <li>
                        <button
                          class="row"
                          data-nav
                          onclick={() => open(item)}
                          oncontextmenu={(e) => {
                            e.preventDefault();
                            itemMenu(item, e, e.currentTarget);
                          }}
                        >
                          <AppIcon kind={item.kind} icon={item.icon} size={18} />
                          <span class="name">{item.name}</span>
                          <span class="when">{relativeTime(item.at)}</span>
                        </button>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </Section>
            {/if}
            {#if config.allApps.visible}
              <Section
                title={t('section.allApps')}
                collapsed={config.allApps.collapsed}
                hint={data.apps.length > 0 ? t('section.items', { count: data.apps.length }) : ''}
                ontoggle={() => setSection('allApps', { collapsed: !config.allApps.collapsed })}
              >
                {@render appList()}
              </Section>
            {/if}
          {/if}
        </div>
      </div>

      {#if appsMounted}
        <div class="layer apps" class:away={view === 'home'} inert={view === 'home'}>
          <div class="content">
            <header class="apps-head">
              <button class="back" data-nav title={t('allApps.back')} aria-label={t('allApps.back')} onclick={closeAllApps}>
                <Glyph name="back" size={16} />
              </button>
              <h2>{t('section.allApps')}</h2>
              {#if data.apps.length > 0}<span class="hint">· {t('section.items', { count: data.apps.length })}</span>{/if}
            </header>
            {@render appList()}
          </div>
        </div>
      {/if}
    </div>

    <div class="rule"></div>
    <footer>
      <button class="text-btn" data-nav onclick={() => (popover = 'sections')}>
        <Glyph name="edit" size={14} on={popover === 'sections'} />{t('footer.editSections')}
      </button>
      {#if notice}<span class="notice" role="status">{notice}</span>{/if}
      <button
        class="square small"
        title={t('quick.title')}
        aria-label={t('quick.title')}
        aria-haspopup="dialog"
        aria-expanded={popover === 'settings'}
        data-nav
        onpointerdown={(e) => popover === 'settings' && e.stopPropagation()}
        onclick={() => (popover = popover === 'settings' ? undefined : 'settings')}
      >
        <Glyph name="settings" size={16} on={popover === 'settings'} />
      </button>
    </footer>

    {#if popover === 'sections'}
      <SectionMenu {config} onclose={() => (popover = undefined)} oncreate={create} />
    {/if}
    {#if popover === 'settings'}
      <QuickSettings onclose={() => (popover = undefined)} onall={() => openSettings()} />
    {/if}
  </div>

  {#if widgets.visible}
    <div class="vrule"></div>
    <WidgetsPanel collapsed={widgets.collapsed} />
  {/if}
  </div>

  {#if settingsOpen}
    <div
      class="settings-layer"
      in:shift={{ size: 'normal', ease: 'bounce', dx: 24 }}
      out:shift={{ size: 'fast', ease: 'exit', dx: 24 }}
    >
      <SettingsView bind:page={settingsPage} onclose={closeSettings} />
    </div>
  {/if}

  {#if openSet}
    <SetDialog
      set={openSet}
      apps={data.apps}
      renameOnOpen={renameNewSet}
      inset={widgetsWidth}
      onclose={() => {
        openSetId = undefined;
        renameNewSet = false;
      }}
      onerror={(name) => showNotice(t('error.launch', { name }))}
    />
  {/if}
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} entries={menu.entries} onclose={() => (menu = undefined)} />
{/if}

{#snippet appList()}
  {#if !data.catalogReady}
    <p class="empty">{t('allApps.loading')}</p>
  {:else if data.apps.length === 0}
    <p class="empty">{t('allApps.empty')}</p>
  {:else}
    <ul class="rows">
      {#each data.apps as app (app.id)}
        <li>
          <button
            class="row"
            data-nav
            onclick={() => open({ id: app.id, name: app.name, kind: 'app', icon: app.icon, missing: false })}
            oncontextmenu={(e) => {
              e.preventDefault();
              itemMenu({ id: app.id, name: app.name, kind: 'app', icon: app.icon, missing: false }, e, e.currentTarget);
            }}
          >
            <AppIcon kind="app" icon={app.icon} size={20} />
            <span class="name">{app.name}</span>
            {#if app.pinned}<span class="pinned"><Glyph name="check" size={14} /></span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

<style>
  /* v9 surface: a vertical gradient (surface top → surface), over Mica / Mica Alt where the theme
     has one; solid themes end on the opaque surface. */
  .window {
    position: relative;
    height: 100%;
    display: flex;
    overflow: hidden;
    transform-origin: top center;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-surface));
    border-radius: var(--zuno-radius-window);
    transition: transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-exit);
  }
  .window.closing {
    transform: scale(0.96) translateY(-6px);
  }
  :global([data-material='solid']) .window {
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-surface-solid));
  }
  /* The 1px window stroke and the 1px top light edge are drawn over the content so they take no
     layout room (860 = 580 + 1 + 279). */
  .window::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 40;
    pointer-events: none;
    border-radius: inherit;
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight);
  }
  /* Rust drops and fades the whole window (Mica included); the content springs open in step. */
  .window.entering {
    animation: window-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce);
  }
  @keyframes window-in {
    from {
      transform: scale(0.94) translateY(-6px);
    }
  }
  /* Tiles and rows pop in one after another as the window opens (≤ 150 ms of stagger). */
  .window.entering :global(:is(.grid, .rows) > *) {
    animation: item-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce) backwards;
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(2)) {
    animation-delay: 22ms;
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(3)) {
    animation-delay: 44ms;
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(4)) {
    animation-delay: 66ms;
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(5)) {
    animation-delay: 88ms;
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(6)) {
    animation-delay: 110ms;
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(n + 7)) {
    animation-delay: 132ms;
  }
  @keyframes item-in {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.94);
    }
  }
  /* Hub content and the settings view are stacked; only opacity and transform animate. */
  .hub {
    flex: 1;
    min-width: 0;
    display: flex;
    transition:
      opacity var(--zuno-motion-duration-normal) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce),
      visibility 0s;
  }
  .hub.away {
    visibility: hidden;
    opacity: 0;
    transform: translateX(-24px) scale(0.985);
    transition:
      opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-exit),
      visibility 0s linear var(--zuno-motion-duration-fast);
  }
  .settings-layer {
    position: absolute;
    inset: 0;
    z-index: 5;
  }
  .drag {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 12px;
    z-index: 50;
  }
  .left {
    position: relative;
    box-sizing: border-box;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 24px 24px 16px;
  }
  .vrule {
    flex: none;
    width: 1px;
    background: var(--zuno-color-stroke);
  }
  .rule {
    flex: none;
    height: 1px;
    background: var(--zuno-color-stroke);
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .search {
    flex: 1;
    height: 34px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 12px;
    color: var(--zuno-color-text-secondary);
    background: var(--zuno-color-card-solid);
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke-strong),
      var(--zuno-shadow-field);
  }
  .search input {
    flex: 1;
    min-width: 0;
    font: inherit;
    font-size: var(--zuno-font-size-control);
    color: var(--zuno-color-text-primary);
    background: none;
    border: 0;
    outline: none;
    padding: 0;
  }
  .search input::placeholder {
    color: var(--zuno-color-text-tertiary);
  }
  .square {
    flex: none;
    width: 34px;
    height: 34px;
    box-sizing: border-box;
    display: grid;
    place-items: center;
    color: var(--zuno-color-glyph);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .square.small {
    width: 30px;
    height: 30px;
  }
  .square:hover {
    background: var(--zuno-color-subtle-hover);
    transform: translateY(-1px);
  }
  .square:active {
    transform: scale(0.93);
  }
  /* Toggled (widgets panel shown, menu open): raised onto a card. */
  .square.on {
    background: var(--zuno-color-card);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke),
      var(--zuno-shadow-card);
  }
  .square:focus-visible,
  .text-btn:focus-visible,
  .link:focus-visible,
  .row:focus-visible,
  .back:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  /* Home and All apps are stacked layers; only transform and opacity animate when switching. */
  .views {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .layer {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    transition:
      transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce),
      opacity var(--zuno-motion-duration-normal) var(--zuno-motion-easing-standard),
      visibility 0s;
  }
  .layer.away {
    visibility: hidden;
    opacity: 0;
    transition:
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-exit),
      opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      visibility 0s linear var(--zuno-motion-duration-fast);
  }
  .home.away {
    transform: translateX(-24px) scale(0.985);
  }
  .apps.away {
    transform: translateX(24px) scale(0.985);
  }
  .content {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, 126px);
    gap: 4px;
  }
  .empty {
    margin: 0 4px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-tertiary);
  }
  .empty.center {
    margin: 40px 0;
    text-align: center;
  }
  .link {
    padding: 0;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition: color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .link:hover {
    color: var(--zuno-color-text-primary);
  }
  .link.accent {
    flex: none;
    color: var(--zuno-color-accent);
  }
  .link.accent:hover {
    color: var(--zuno-color-accent);
    text-decoration: underline;
  }
  .strip {
    height: 36px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--zuno-color-text-tertiary);
  }
  .dot.live {
    background: var(--zuno-color-success);
    box-shadow: var(--zuno-shadow-success);
  }
  .strip-name {
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
    white-space: nowrap;
  }
  .strip-count {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
  }
  .rows.tight {
    gap: 2px;
  }
  .rows li {
    content-visibility: auto;
    contain-intrinsic-size: auto 36px;
  }
  .row {
    width: 100%;
    height: 36px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 10px;
    font: inherit;
    font-size: var(--zuno-font-size-control);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .row .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row .when {
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-tertiary);
  }
  .row .pinned {
    display: grid;
    color: var(--zuno-color-text-tertiary);
  }
  .row:hover {
    background: var(--zuno-color-subtle-hover);
    transform: translateX(2px);
  }
  .row:active {
    transform: scale(0.985);
  }
  .apps-head {
    height: 32px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .apps-head h2 {
    margin: 0;
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .apps-head .hint {
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-tertiary);
  }
  .back {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    color: var(--zuno-color-glyph);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .back:hover {
    background: var(--zuno-color-subtle-hover);
    transform: translateX(-2px);
  }
  .back:active {
    transform: scale(0.93);
  }
  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .text-btn {
    height: 30px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .text-btn > :global(.glyph) {
    color: var(--zuno-color-glyph);
  }
  .text-btn:hover {
    background: var(--zuno-color-subtle-hover);
    transform: translateY(-1px);
  }
  .text-btn:active {
    transform: scale(0.95);
  }
  .notice {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-danger);
  }
  footer .square {
    margin-left: auto;
  }
</style>
