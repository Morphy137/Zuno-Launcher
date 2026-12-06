<script lang="ts">
  import { onMount } from 'svelte';
  import {
    addPath,
    addToSet,
    createSet,
    deleteSet,
    hideMain,
    launchItem,
    pinItem,
    reportPaint,
    setSection,
    setWidgetsOpen,
    unpinItem,
    type ItemView,
    type SectionId,
  } from './lib/bridge';
  import { hub } from './lib/hub.svelte';
  import { t } from './lib/i18n.svelte';
  import { arrowDirections, moveFocus } from './lib/nav';
  import AppIcon from './components/AppIcon.svelte';
  import ContextMenu, { type MenuEntry } from './components/ContextMenu.svelte';
  import EditSections from './components/EditSections.svelte';
  import Glyph from './components/Glyph.svelte';
  import Section from './components/Section.svelte';
  import SetDialog from './components/SetDialog.svelte';
  import SetTile from './components/SetTile.svelte';
  import SettingsPopover from './components/SettingsPopover.svelte';
  import Tile from './components/Tile.svelte';
  import WidgetsPanel from './components/WidgetsPanel.svelte';

  let content: HTMLDivElement;
  let search = $state<HTMLInputElement>();
  let query = $state('');
  let openSetId = $state<string>();
  let renameNewSet = $state(false);
  let menu = $state<{ x: number; y: number; entries: MenuEntry[] }>();
  let popover = $state<'sections' | 'settings'>();
  let notice = $state('');
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;

  const data = $derived(hub());
  const config = $derived(data.hub);
  const openSet = $derived(data.sets.find((s) => s.id === openSetId));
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

  const sections: SectionId[] = ['pinned', 'recent', 'runningSets', 'allApps'];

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

  function moreMenu(anchor: HTMLElement) {
    const rect = anchor.getBoundingClientRect();
    menu = {
      x: rect.right - 200,
      y: rect.bottom + 4,
      entries: [
        {
          label: t('header.more.newSet'),
          run: async () => {
            renameNewSet = true;
            openSetId = await createSet();
          },
        },
        { label: t('header.more.addFolder'), run: () => addPath('folder', { to: 'pinned' }), separated: true },
        { label: t('header.more.addScript'), run: () => addPath('script', { to: 'pinned' }) },
      ],
    };
  }

  function showAllApps() {
    setSection('allApps', { visible: true, collapsed: false });
    // The section renders on the next push from Rust; scroll once it exists.
    setTimeout(() => content.querySelector('#all-apps')?.scrollIntoView({ block: 'start' }), 80);
  }

  function resetView() {
    query = '';
    openSetId = undefined;
    renameNewSet = false;
    menu = undefined;
    popover = undefined;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      // Overlays (set, popovers, menu) own Esc while open; whichever listener runs first, the
      // event is either already defaultPrevented or an overlay is still registered here.
      if (e.defaultPrevented || openSetId || menu || popover) return;
      e.preventDefault();
      if (searching) query = '';
      else hideMain();
      return;
    }
    if (openSetId || menu || popover) return;
    const target = e.target as HTMLElement;
    const typing = target instanceof HTMLInputElement || target instanceof HTMLSelectElement;
    const direction = arrowDirections[e.key];
    if (direction && (!typing || (target === search && direction === 'down'))) {
      if (moveFocus(content.parentElement as HTMLElement, direction)) e.preventDefault();
    } else if (e.key === 'Enter' && target === search && results[0]) {
      const first = results[0];
      if (first.type === 'set') openSetId = first.setId;
      else open(first.item);
    } else if (!typing && e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) {
      search?.focus();
    }
  }

  onMount(() => {
    search?.focus();
    // First paint after load (cold) and after every show (warm), for the performance budget.
    const reportAfterPaint = (kind: 'cold' | 'warm') =>
      requestAnimationFrame(() => requestAnimationFrame(() => reportPaint(kind)));
    reportAfterPaint('cold');
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') resetView();
      else {
        search?.focus();
        reportAfterPaint('warm');
      }
    };
    document.addEventListener('visibilitychange', onVisibility);
    return () => document.removeEventListener('visibilitychange', onVisibility);
  });
</script>

<svelte:window {onkeydown} />

<div class="window">
  <div class="drag" data-tauri-drag-region></div>

  <div class="main">
    <div class="bar">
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
      <button
        class="square toggle"
        class:on={config.widgetsOpen}
        aria-pressed={config.widgetsOpen}
        title={t('header.widgets')}
        aria-label={t('header.widgets')}
        data-nav
        onclick={() => setWidgetsOpen(!config.widgetsOpen)}
      >
        <Glyph name="panel" size={16} />
      </button>
      <button class="square" title={t('header.more')} aria-label={t('header.more')} data-nav onclick={(e) => moreMenu(e.currentTarget)}>
        <Glyph name="more" size={16} />
      </button>
    </div>

    <div class="content" bind:this={content}>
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
        {#each sections as id (id)}
          {#if config[id].visible}
            {#if id === 'pinned'}
              <Section
                title={t('section.pinned')}
                collapsed={config.pinned.collapsed}
                ontoggle={() => setSection('pinned', { collapsed: !config.pinned.collapsed })}
              >
                {#snippet aside()}
                  <button class="link" data-nav onclick={showAllApps}>{t('section.allApps.link')}</button>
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
            {:else if id === 'recent'}
              <Section
                title={t('section.recent')}
                collapsed={config.recent.collapsed}
                hint={data.recent.length > 0 ? t('section.items', { count: data.recent.length }) : ''}
                ontoggle={() => setSection('recent', { collapsed: !config.recent.collapsed })}
              >
                {#if data.recent.length === 0}
                  <p class="empty">{t('recent.empty')}</p>
                {:else}
                  <div class="grid">
                    {#each data.recent as item (item.id)}
                      <Tile {item} onopen={() => open(item)} oncontext={(e, a) => itemMenu(item, e, a)} />
                    {/each}
                  </div>
                {/if}
              </Section>
            {:else if id === 'runningSets'}
              <Section
                title={t('section.runningSets')}
                collapsed={config.runningSets.collapsed}
                ontoggle={() => setSection('runningSets', { collapsed: !config.runningSets.collapsed })}
              >
                <p class="empty">{t('running.empty')}</p>
              </Section>
            {:else}
              <div id="all-apps">
                <Section
                  title={t('section.allApps')}
                  collapsed={config.allApps.collapsed}
                  hint={data.apps.length > 0 ? t('section.items', { count: data.apps.length }) : ''}
                  ontoggle={() => setSection('allApps', { collapsed: !config.allApps.collapsed })}
                >
                  {#if !data.catalogReady}
                    <p class="empty">{t('allApps.loading')}</p>
                  {:else if data.apps.length === 0}
                    <p class="empty">{t('allApps.empty')}</p>
                  {:else}
                    <ul class="apps">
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
                            <AppIcon kind="app" icon={app.icon} size={24} />
                            <span>{app.name}</span>
                            {#if app.pinned}<Glyph name="check" size={14} />{/if}
                          </button>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                </Section>
              </div>
            {/if}
          {/if}
        {/each}
      {/if}
    </div>

    <footer>
      <button class="text-btn" data-nav onclick={() => (popover = 'sections')}>
        <Glyph name="edit" size={14} />{t('footer.editSections')}
      </button>
      {#if notice}<span class="notice" role="status">{notice}</span>{/if}
      <button class="square small" title={t('settings.title')} aria-label={t('settings.title')} data-nav onclick={() => (popover = 'settings')}>
        <Glyph name="settings" size={16} />
      </button>
    </footer>
  </div>

  <WidgetsPanel open={config.widgetsOpen} />

  {#if openSet}
    <SetDialog
      set={openSet}
      apps={data.apps}
      renameOnOpen={renameNewSet}
      onclose={() => {
        openSetId = undefined;
        renameNewSet = false;
      }}
      onerror={(name) => showNotice(t('error.launch', { name }))}
    />
  {/if}
  {#if popover === 'sections'}
    <EditSections {config} onclose={() => (popover = undefined)} />
  {:else if popover === 'settings'}
    <SettingsPopover hotkey={data.hotkey} dockHotkey={data.dockHotkey} onclose={() => (popover = undefined)} />
  {/if}
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} entries={menu.entries} onclose={() => (menu = undefined)} />
{/if}

<style>
  .window {
    position: relative;
    box-sizing: border-box;
    height: 100%;
    display: flex;
    overflow: hidden;
    background: var(--zuno-color-surface);
    border: 1px solid var(--zuno-color-stroke-strong);
    border-radius: var(--zuno-radius-window);
  }
  .drag {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 10px;
    z-index: 1;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px 24px 12px;
  }
  .bar {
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
    border: 1px solid var(--zuno-color-stroke-strong);
    border-radius: var(--zuno-radius-control);
  }
  .search:focus-within {
    border-bottom: 2px solid var(--zuno-color-accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    font: inherit;
    font-size: 13px;
    color: var(--zuno-color-text-primary);
    background: none;
    border: 0;
    outline: none;
  }
  .search input::placeholder {
    color: var(--zuno-color-text-tertiary);
  }
  .square {
    flex: none;
    width: 34px;
    height: 34px;
    display: grid;
    place-items: center;
    color: var(--zuno-color-text-primary);
    background: none;
    border: 1px solid transparent;
    border-radius: var(--zuno-radius-control);
  }
  .square.small {
    width: 30px;
    height: 30px;
  }
  .square:hover {
    background: var(--zuno-color-card);
  }
  .square.toggle.on {
    color: var(--zuno-color-accent);
    background: var(--zuno-color-card);
    border-color: var(--zuno-color-stroke);
  }
  .square:focus-visible,
  .text-btn:focus-visible,
  .link:focus-visible,
  .row:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  .content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding-right: 4px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, 126px);
    gap: 4px;
  }
  .empty {
    margin: 4px;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-tertiary);
  }
  .empty.center {
    margin: 40px 0;
    text-align: center;
  }
  .link {
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
  }
  .link:hover {
    color: var(--zuno-color-text-primary);
  }
  .apps {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
  }
  .apps li {
    content-visibility: auto;
    contain-intrinsic-size: auto 36px;
  }
  .row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 5px 8px;
    font: inherit;
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
  }
  .row span {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row:hover {
    background: var(--zuno-color-card);
  }
  .row :global(svg) {
    color: var(--zuno-color-text-tertiary);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--zuno-color-stroke);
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
  }
  .text-btn:hover {
    background: var(--zuno-color-card);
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
