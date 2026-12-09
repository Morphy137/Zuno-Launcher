<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import {
    addPath,
    addToSet,
    createSet,
    deleteSet,
    hideApp,
    hideMain,
    isMainMaximized,
    launchItem,
    minimizeMain,
    movePinned,
    onMainClosing,
    onMainOpening,
    onMainResized,
    onMainReveal,
    onMainSettled,
    onUiScale,
    onSettingsRequest,
    pinItem,
    reportPaint,
    mainPainted,
    setSection,
    setWidgetsCollapsed,
    takeSettingsRequest,
    toggleMaximizeMain,
    unpinItem,
    type ItemView,
    type PinnedView,
    type SubscriptionView,
  } from './lib/bridge';
  import { hub } from './lib/hub.svelte';
  import { t } from './lib/i18n.svelte';
  import { flip } from 'svelte/animate';
  import { duration, easing, shift } from './lib/motion';
  import { arrowDirections, moveFocus } from './lib/nav';
  import { PointerGate } from './lib/pointer-gate.svelte';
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
  import { tileMetrics } from './lib/layout.svelte';
  import WidgetsPanel from './components/WidgetsPanel.svelte';
  import SubscriptionDialog from './components/widgets/SubscriptionDialog.svelte';

  let search = $state<HTMLInputElement>();
  let query = $state('');
  /** The search field has focus: it lights up and its glyph takes the accent. */
  let searchFocused = $state(false);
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
  let enterSeq = 0;
  let windowEl: HTMLDivElement;
  /** No hover or clicks while the window opens or closes. */
  const gate = new PointerGate();
  let closing = $state(false);
  // The settings view (v8 SA) replaces the hub content inside the same window.
  let settingsOpen = $state(false);
  let settingsPage = $state<SettingsPage>('general');
  let maximized = $state(false);
  /** The interface size just changed: the content settles into the new zoom. */
  let rescaling = $state(false);
  /** Subscription being edited (`null`: a new one); the dialog is closed while undefined. */
  let editing = $state<SubscriptionView | null>();

  const data = $derived(hub());
  const config = $derived(data.hub);
  const openSet = $derived(data.sets.find((s) => s.id === openSetId));
  /** Rail or panel as last chosen here, ahead of the config Rust pushes back. */
  let collapsedChoice = $state<boolean>();
  const widgetsCollapsed = $derived(collapsedChoice ?? config.widgets.collapsed);
  // Right-hand area of the window that overlays leave clear: divider plus panel or rail.
  const widgetsWidth = $derived(widgetsCollapsed ? 80 : 280);
  /** Left column width held while the window changes width, so nothing in it reflows. */
  const tiles = $derived(tileMetrics());
  let heldLeft = $state<number>();
  let leftEl: HTMLDivElement;
  let releaseTimer: ReturnType<typeof setTimeout> | undefined;
  /** Full resting height held during the curtain unfold/fold so the layout never reflows. */
  let heldHeight = $state<number>();
  let heightTimer: ReturnType<typeof setTimeout> | undefined;
  const pinnedIds = $derived(
    new Set(data.pinned.flatMap((p) => (p.type === 'item' ? [p.item.id] : []))),
  );
  const hiddenIds = $derived(new Set(data.hidden.map((a) => a.id)));
  const catalogIds = $derived(new Set(data.apps.map((a) => a.id)));
  const needle = $derived(query.trim().toLowerCase());
  const searching = $derived(needle !== '');
  /** Recent opens upward from its footer toggle, on the home view only. */
  const recentOpen = $derived(config.recent.visible && !config.recent.collapsed && !searching && view === 'home');

  type Result =
    | { type: 'set'; setId: string; name: string; count: number; preview: ItemView[] }
    | { type: 'item'; item: ItemView };

  // Flat search list ranked by frequency and recency first, then prefix/pinned/alphabetical order.
  const results = $derived.by<Result[]>(() => {
    if (!searching) return [];
    const matches = (name: string) => name.toLowerCase().includes(needle);
    const ranked: {
      result: Result;
      launchCount: number;
      lastUsedAt: number;
      startsWith: boolean;
      pinned: boolean;
      name: string;
    }[] = [];
    const seen = new Set<string>();
    for (const p of data.pinned) {
      if (p.type === 'set') {
        if (matches(p.name)) {
          ranked.push({
            result: p,
            launchCount: 0,
            lastUsedAt: 0,
            startsWith: p.name.toLowerCase().startsWith(needle),
            pinned: true,
            name: p.name,
          });
        }
      } else if (!hiddenIds.has(p.item.id) && matches(p.item.name)) {
        seen.add(p.item.id);
        ranked.push({
          result: p,
          launchCount: p.item.launchCount,
          lastUsedAt: p.item.lastUsedAt,
          startsWith: p.item.name.toLowerCase().startsWith(needle),
          pinned: true,
          name: p.item.name,
        });
      }
    }
    for (const app of data.apps) {
      if (!seen.has(app.id) && matches(app.name)) {
        ranked.push({
          result: {
            type: 'item',
            item: {
              id: app.id,
              name: app.name,
              kind: 'app',
              icon: app.icon,
              missing: false,
              launchCount: app.launchCount,
              lastUsedAt: app.lastUsedAt,
            },
          },
          launchCount: app.launchCount,
          lastUsedAt: app.lastUsedAt,
          startsWith: app.name.toLowerCase().startsWith(needle),
          pinned: app.pinned,
          name: app.name,
        });
      }
    }
    ranked.sort(
      (a, b) =>
        b.launchCount - a.launchCount ||
        b.lastUsedAt - a.lastUsedAt ||
        Number(b.startsWith) - Number(a.startsWith) ||
        Number(b.pinned) - Number(a.pinned) ||
        a.name.localeCompare(b.name),
    );
    return ranked.map((entry) => entry.result);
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

  /** Move left / right entries of a Pinned tile at `index` (the keyboard alternative to dragging). */
  function moveEntries(key: string, index: number): MenuEntry[] {
    const entries: MenuEntry[] = [];
    if (index > 0) entries.push({ label: t('menu.moveLeft'), separated: true, run: () => movePinned(key, index - 1) });
    if (index < data.pinned.length - 1)
      entries.push({ label: t('menu.moveRight'), separated: index === 0, run: () => movePinned(key, index + 1) });
    return entries;
  }

  /** `pinnedIndex`: the tile's place when the menu opens from the Pinned grid. */
  function itemMenu(item: ItemView, event: MouseEvent | KeyboardEvent, anchor: HTMLElement, pinnedIndex?: number) {
    const pinned = pinnedIds.has(item.id);
    const entries: MenuEntry[] = [
      { label: t('menu.open'), run: () => open(item) },
      pinned
        ? { label: t('menu.unpin'), run: () => unpinItem(item.id) }
        : { label: t('menu.pin'), run: () => pinItem(item.id) },
    ];
    if (pinnedIndex !== undefined) entries.push(...moveEntries(item.id, pinnedIndex));
    data.sets.forEach((set, i) =>
      entries.push({ label: t('menu.addToSet', { name: set.name }), run: () => addToSet(set.id, item.id), separated: i === 0 }),
    );
    entries.push({
      label: t('menu.addToNewSet'),
      separated: data.sets.length === 0,
      run: async () => addToSet(await createSet(), item.id),
    });
    // Catalog apps outside the Pinned grid can be hidden from All apps and search.
    if (pinnedIndex === undefined && item.kind === 'app' && catalogIds.has(item.id))
      entries.push({ label: t('menu.hide'), separated: true, run: () => hideApp(item.id) });
    menu = { ...anchorPoint(event, anchor), entries };
  }

  function setMenu(setId: string, event: MouseEvent | KeyboardEvent, anchor: HTMLElement, pinnedIndex?: number) {
    menu = {
      ...anchorPoint(event, anchor),
      entries: [
        { label: t('menu.open'), run: () => (openSetId = setId) },
        ...(pinnedIndex === undefined ? [] : moveEntries(`set:${setId}`, pinnedIndex)),
        { label: t('menu.deleteSet'), danger: true, separated: true, run: () => deleteSet(setId) },
      ],
    };
  }

  // ---- Drag to reorder the Pinned grid ---------------------------------------------------------

  const DRAG_THRESHOLD = 5;
  const keyOf = (p: PinnedView) => (p.type === 'set' ? `set:${p.setId}` : p.item.id);

  let grid = $state<HTMLDivElement>();
  /** Tile order while dragging, and until Rust pushes the saved order. */
  let order = $state<string[] | null>(null);
  let drag = $state<{
    key: string;
    pointerId: number;
    from: number;
    startX: number;
    startY: number;
    x: number;
    y: number;
    /** Pointer offset inside the tile when the drag started. */
    grabX: number;
    grabY: number;
    active: boolean;
  } | null>(null);
  /** Swallows the click that ends a drag. */
  let justDragged = false;

  const pinnedShown = $derived.by(() => {
    if (!order) return data.pinned;
    const byKey = new Map(data.pinned.map((p) => [keyOf(p), p]));
    const ordered = order.flatMap((k) => byKey.get(k) ?? []);
    return ordered.length === data.pinned.length ? ordered : data.pinned;
  });

  // Tiles glide only when the tile list changes (drag, move, pin, unpin). A width change (the
  // widgets panel, a window resize) reflows them in place: animating that from the old layout
  // made them fly across the grid and snap back.
  let shownKeys = '';
  let listChanged = false;
  $effect.pre(() => {
    const keys = pinnedShown.map(keyOf).join('\n');
    listChanged = keys !== shownKeys;
    shownKeys = keys;
  });
  function reorder(node: Element, rects: { from: DOMRect; to: DOMRect }, params: Parameters<typeof flip>[2]) {
    return listChanged ? flip(node, rects, params) : { duration: 0 };
  }

  // A pushed state replaces the provisional order (the saved one, or a change made elsewhere).
  $effect(() => {
    void data.pinned;
    untrack(() => {
      if (!drag?.active) order = null;
    });
  });

  /** Grid metrics in CSS px: cell pitch and column count. */
  function metrics() {
    const rect = grid!.getBoundingClientRect();
    const cell = grid!.firstElementChild as HTMLElement | null;
    const width = cell?.offsetWidth ?? 126;
    const height = cell?.offsetHeight ?? 84;
    const gap = Number.parseFloat(getComputedStyle(grid!).columnGap) || 0;
    const cols = Math.max(1, Math.floor((rect.width + gap) / (width + gap)));
    return { rect, width, height, gap, cols };
  }

  const dragOffset = $derived.by(() => {
    if (!drag?.active || !order || !grid) return null;
    const m = metrics();
    const index = order.indexOf(drag.key);
    const slotX = (index % m.cols) * (m.width + m.gap);
    const slotY = Math.floor(index / m.cols) * (m.height + m.gap);
    return { x: drag.x - drag.grabX - m.rect.left - slotX, y: drag.y - drag.grabY - m.rect.top - slotY };
  });

  function startDrag(e: PointerEvent, key: string, index: number) {
    if (e.button !== 0 || searching) return;
    const cell = (e.currentTarget as HTMLElement).getBoundingClientRect();
    drag = {
      key,
      pointerId: e.pointerId,
      from: index,
      startX: e.clientX,
      startY: e.clientY,
      x: e.clientX,
      y: e.clientY,
      grabX: e.clientX - cell.left,
      grabY: e.clientY - cell.top,
      active: false,
    };
  }

  function moveDrag(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    if (!drag.active) {
      if (Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) < DRAG_THRESHOLD) return;
      drag.active = true;
      order = data.pinned.map(keyOf);
      menu = undefined;
      grid?.setPointerCapture(e.pointerId);
    }
    drag.x = e.clientX;
    drag.y = e.clientY;
    const m = metrics();
    // The slot under the dragged tile's centre.
    const cx = e.clientX - drag.grabX + m.width / 2 - m.rect.left;
    const cy = e.clientY - drag.grabY + m.height / 2 - m.rect.top;
    const col = Math.min(m.cols - 1, Math.max(0, Math.floor(cx / (m.width + m.gap))));
    const row = Math.max(0, Math.floor(cy / (m.height + m.gap)));
    const target = Math.min(order!.length - 1, row * m.cols + col);
    const current = order!.indexOf(drag.key);
    if (target !== current) {
      const next = order!.filter((k) => k !== drag!.key);
      next.splice(target, 0, drag.key);
      order = next;
    }
  }

  function endDrag(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    const { key, from, active } = drag;
    drag = null;
    if (!active) return;
    justDragged = true;
    setTimeout(() => (justDragged = false), 0);
    const to = order?.indexOf(key) ?? from;
    if (to !== from) movePinned(key, to);
    else order = null;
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

  /**
   * Expands the widgets panel or folds it into the rail as one motion anchored at the left edge:
   * the left column keeps its width and the final panel content is already laid out before the
   * window starts moving, so only the window's right edge travels.
   */
  async function setWidgets(collapsed: boolean) {
    if (collapsed === widgetsCollapsed) return;
    clearTimeout(releaseTimer);
    if (!maximized) heldLeft = leftEl.getBoundingClientRect().width;
    collapsedChoice = collapsed;
    await tick();
    await new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())));
    setWidgetsCollapsed(collapsed);
    // Safety net if the end of the native motion is missed.
    releaseTimer = setTimeout(releaseLeft, duration('fast') + 600);
  }

  function releaseLeft() {
    clearTimeout(releaseTimer);
    heldLeft = undefined;
  }

  // The pushed config takes over from the local choice once it agrees.
  $effect(() => {
    const pushed = config.widgets.collapsed;
    untrack(() => {
      if (collapsedChoice === pushed) collapsedChoice = undefined;
    });
  });

  async function toggleMaximize() {
    maximized = await toggleMaximizeMain();
  }

  function holdHeight(height: number | null | undefined, releaseAfterMs?: number) {
    if (!height || height <= 0) return;
    heldHeight = height;
    clearTimeout(heightTimer);
    if (releaseAfterMs !== undefined) {
      heightTimer = setTimeout(releaseHeight, releaseAfterMs);
    }
  }

  function releaseHeight() {
    clearTimeout(heightTimer);
    heldHeight = undefined;
  }

  /**
   * Runs the content's open motion when Rust reveals the window. The class is only dropped once
   * every animation (the staggered tiles included) has ended, so nothing snaps into place.
   */
  async function playEnter(height?: number | null) {
    holdHeight(height, duration('normal') + 400);
    const seq = ++enterSeq;
    closing = false;
    if (duration('normal') <= 0) {
      entering = false;
      gate.settle(windowEl);
      return;
    }
    if (entering) {
      entering = false;
      await tick();
      if (seq !== enterSeq) return;
    }
    entering = true;
    gate.settle(windowEl);
    await tick();
    const running = windowEl.getAnimations({ subtree: true }).filter(
      (a) => Number.isFinite(Number(a.effect?.getComputedTiming().endTime)),
    );
    await Promise.allSettled(running.map((a) => a.finished));
    if (seq === enterSeq) entering = false;
  }

  function syncMaximized() {
    isMainMaximized().then((m) => (maximized = m));
  }

  function openSettings(page: SettingsPage = 'general') {
    popover = undefined;
    settingsPage = page;
    settingsOpen = true;
  }

  function closeSettings() {
    settingsOpen = false;
    search?.focus();
  }

  function resetView() {
    releaseHeight();
    enterSeq++;
    entering = false;
    closing = false;
    settingsOpen = false;
    query = '';
    openSetId = undefined;
    renameNewSet = false;
    menu = undefined;
    popover = undefined;
    editing = undefined;
    drag = null;
    order = null;
    view = 'home';
    appsMounted = false;
  }

  function onkeydown(e: KeyboardEvent) {
    // The settings view handles its own keys.
    if (settingsOpen) return;
    if (e.key === 'Escape') {
      // Overlays (set, popovers, menu) own Esc while open; whichever listener runs first, the
      // event is either already defaultPrevented or an overlay is still registered here.
      if (e.defaultPrevented || openSetId || menu || popover || editing !== undefined) return;
      e.preventDefault();
      if (searching) query = '';
      else if (view === 'apps') closeAllApps();
      else hideMain();
      return;
    }
    if (openSetId || menu || popover || editing !== undefined) return;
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
    syncMaximized();
    // First paint after load (cold) and after every show (warm), for the performance budget.
    // The window is revealed (uncloaked, fading in) once `mainPainted` returns.
    const reportAfterPaint = (kind: 'cold' | 'warm') =>
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          mainPainted();
          reportPaint(kind);
        }),
      );
    const prepareOpen = (height?: number | null) => {
      holdHeight(height, duration('normal') + 600);
      closing = false;
      syncMaximized();
      search?.focus();
      reportAfterPaint('warm');
    };
    reportAfterPaint('cold');
    const onVisibility = () => {
      if (document.visibilityState === 'hidden') resetView();
      else prepareOpen();
    };
    const unlistenOpening = onMainOpening(prepareOpen);
    const unlistenReveal = onMainReveal(playEnter);
    const unlistenSettled = onMainSettled(releaseHeight);
    const unlistenClosing = onMainClosing((height) => {
      holdHeight(height ?? windowEl.getBoundingClientRect().height);
      enterSeq++;
      entering = false;
      closing = true;
      gate.close();
    });
    const unlistenResized = onMainResized(releaseLeft);
    const takeSettings = () => takeSettingsRequest().then((asked) => asked && openSettings());
    takeSettings();
    const unlistenSettings = onSettingsRequest(takeSettings);
    const unlistenScale = onUiScale(() => {
      rescaling = false;
      requestAnimationFrame(() => (rescaling = true));
    });
    window.addEventListener('resize', syncMaximized);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.removeEventListener('resize', syncMaximized);
      document.removeEventListener('visibilitychange', onVisibility);
      unlistenOpening.then((u) => u());
      unlistenReveal.then((u) => u());
      unlistenSettled.then((u) => u());
      unlistenClosing.then((u) => u());
      unlistenResized.then((u) => u());
      unlistenSettings.then((u) => u());
      unlistenScale.then((u) => u());
    };
  });
</script>

<svelte:window {onkeydown} onpointermove={gate.move} />

<div
  class="window"
  class:entering
  class:closing
  class:maximized
  class:rescaling
  class:blocked={gate.blocked}
  style:--tile-w="{tiles.width}px"
  style:--tile-gap="{tiles.gap}px"
  bind:this={windowEl}
>
  <div class="stage" style:height={heldHeight === undefined ? null : `${heldHeight}px`}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header class="titlebar" data-tauri-drag-region ondblclick={toggleMaximize}>
    <div class="title-brand" aria-hidden="true">
      <span class="title-mark">Z</span>
      <span class="title-text">{t('main.title')}</span>
    </div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="win-controls" ondblclick={(e) => e.stopPropagation()}>
      <button
        class="win-btn"
        title={t('window.minimize')}
        aria-label={t('window.minimize')}
        onclick={minimizeMain}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1 5h8" stroke="currentColor" stroke-width="1" stroke-linecap="round" />
        </svg>
      </button>
      <button
        class="win-btn"
        title={t(maximized ? 'window.restore' : 'window.maximize')}
        aria-label={t(maximized ? 'window.restore' : 'window.maximize')}
        onclick={toggleMaximize}
      >
        {#if maximized}
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <rect x="1.5" y="3" width="5.5" height="5.5" rx="0.8" fill="none" stroke="currentColor" stroke-width="1" />
            <path d="M3 3V1.8c0-.44.36-.8.8-.8H8.2c.44 0 .8.36.8.8v4.4c0 .44-.36.8-.8.8H7" fill="none" stroke="currentColor" stroke-width="1" />
          </svg>
        {:else}
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <rect x="1.5" y="1.5" width="7" height="7" rx="0.8" fill="none" stroke="currentColor" stroke-width="1" />
          </svg>
        {/if}
      </button>
      <button
        class="win-btn close"
        title={t('window.close')}
        aria-label={t('window.close')}
        onclick={hideMain}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M2 2l6 6M8 2L2 8" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" />
        </svg>
      </button>
    </div>
  </header>

  <div class="workspace" onanimationend={(e) => e.target === e.currentTarget && (rescaling = false)}>
  <div class="hub" class:away={settingsOpen} inert={settingsOpen}>
  <div class="left" data-tauri-drag-region bind:this={leftEl} style:flex={heldLeft === undefined ? null : `0 0 ${heldLeft}px`}>
    <div class="bar" data-tauri-drag-region>
      <label class="search" class:focused={searchFocused}>
        <Glyph name="search" size={16} on={searchFocused} />
        <input
          bind:this={search}
          bind:value={query}
          onfocus={() => (searchFocused = true)}
          onblur={() => (searchFocused = false)}
          data-nav
          type="text"
          placeholder={t('search.placeholder')}
          aria-label={t('search.placeholder')}
          autocomplete="off"
          spellcheck="false"
        />
      </label>
      <button class="link all-apps" class:on={view === 'apps'} data-nav onclick={openAllApps}>
        {t('section.allApps.link')}
      </button>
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
                      setId={result.setId}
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
            {#if data.pinned.length === 0}
              <p class="empty">{t('pinned.empty')}</p>
            {:else}
              <div
                class="grid"
                role="list"
                aria-label={t('section.pinned')}
                class:sorting={drag?.active}
                bind:this={grid}
                onpointermove={moveDrag}
                onpointerup={endDrag}
                onpointercancel={endDrag}
                onclickcapture={(e) => justDragged && e.stopPropagation()}
              >
                {#each pinnedShown as pin, index (keyOf(pin))}
                  {@const key = keyOf(pin)}
                  {@const dragging = drag?.active && drag.key === key}
                  <div
                    class="cell"
                    role="listitem"
                    class:dragging
                    style:transform={dragging && dragOffset ? `translate(${dragOffset.x}px, ${dragOffset.y}px)` : null}
                    animate:reorder={{ duration: dragging ? 0 : duration('normal'), easing: easing('spring') }}
                    onpointerdown={(e) => startDrag(e, key, index)}
                  >
                    {#if pin.type === 'set'}
                      <SetTile
                        setId={pin.setId}
                        name={pin.name}
                        preview={pin.preview}
                        onopen={() => (openSetId = pin.setId)}
                        oncontext={(e, a) => setMenu(pin.setId, e, a, index)}
                      />
                    {:else}
                      <Tile
                        item={pin.item}
                        onopen={() => open(pin.item)}
                        oncontext={(e, a) => itemMenu(pin.item, e, a, index)}
                      />
                    {/if}
                  </div>
                {/each}
              </div>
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

    {#if config.recent.visible}
      <!-- Recent opens upward from its footer toggle so the Pinned grid keeps the space. -->
      <div class="recent" class:open={recentOpen} inert={!recentOpen}>
        <div class="clip">
          <div class="body">
            {#if data.recent.length === 0}
              <p class="empty">{t('recent.empty')}</p>
            {:else}
              <ul class="rows tight" aria-label={t('section.recent')}>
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
          </div>
        </div>
      </div>
    {/if}
    <div class="rule"></div>
    <footer>
      {#if config.recent.visible}
        <button
          class="text-btn recent-toggle"
          data-nav
          aria-expanded={recentOpen}
          aria-label={t(config.recent.collapsed ? 'section.expand' : 'section.collapse', { name: t('section.recent') })}
          onclick={() => setSection('recent', { collapsed: !config.recent.collapsed })}
        >
          <span class="chevron" class:open={!config.recent.collapsed}><Glyph name="chevronDown" size={12} /></span>
          <span class="label">{t('section.recent')}</span>
          {#if data.recent.length > 0}<span class="hint">· {t('section.items', { count: data.recent.length })}</span>{/if}
        </button>
      {/if}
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

  <div class="vrule"></div>
  <!-- While the window changes width the slot fills what is left, so the panel is revealed or
       covered by the moving right edge instead of reflowing. -->
  <div class="panel-slot" class:held={heldLeft !== undefined}>
    <WidgetsPanel
      collapsed={widgetsCollapsed}
      widgets={data.widgets}
      ontoggle={setWidgets}
      onmenu={(x, y, entries) => (menu = { x, y, entries })}
      onopenset={(setId) => (openSetId = setId)}
      onedit={(entry) => (editing = entry)}
    />
  </div>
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

  {#if editing !== undefined}
    <SubscriptionDialog entry={editing} apps={data.apps} onclose={() => (editing = undefined)} />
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
  </div>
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
            onclick={() =>
              open({
                id: app.id,
                name: app.name,
                kind: 'app',
                icon: app.icon,
                missing: false,
                launchCount: app.launchCount,
                lastUsedAt: app.lastUsedAt,
              })}
            oncontextmenu={(e) => {
              e.preventDefault();
              itemMenu(
                {
                  id: app.id,
                  name: app.name,
                  kind: 'app',
                  icon: app.icon,
                  missing: false,
                  launchCount: app.launchCount,
                  lastUsedAt: app.lastUsedAt,
                },
                e,
                e.currentTarget,
              );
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
  /* v9 surface: keeps 100% flush with the DWM Mica frame (never scaled/translated at root). */
  .window {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: linear-gradient(var(--zuno-color-backdrop-top), var(--zuno-color-backdrop));
    border-radius: var(--zuno-radius-window);
  }
  .window.maximized {
    border-radius: 0;
  }
  .stage {
    flex: none;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .workspace {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: hidden;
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
  .window.blocked {
    pointer-events: none;
  }
  /* Open / close (curtain unfold / fold): Rust grows the window vertically from a thin top
     strip to its resting height (keeping DWM shadow and Mica live) while the stage holds its full
     height so nothing reflows; inside, the titlebar and workspace glide down into place. */
  .window.entering .titlebar {
    animation: title-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter) backwards;
  }
  .window.entering .workspace {
    animation: curtain-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-enter) backwards;
  }
  @keyframes title-in {
    from {
      opacity: 0.45;
      transform: translateY(-6px);
    }
  }
  @keyframes curtain-in {
    from {
      opacity: 0.25;
      transform: translateY(-16px);
    }
  }
  .window.closing .titlebar {
    opacity: 0.6;
    transition: opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-exit);
  }
  .window.closing .workspace {
    opacity: 0.35;
    transform: translateY(-12px);
    transition:
      opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-exit),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-exit);
  }
  /* Interface size change: the zoomed content settles in while the window resizes around it. */
  .window.rescaling .workspace {
    animation: rescale-in var(--zuno-motion-duration-slow) var(--zuno-motion-easing-enter);
  }
  @keyframes rescale-in {
    from {
      opacity: 0.4;
      filter: blur(3px);
    }
  }
  /* Tiles and rows follow one after another, within the window's own open time. */
  .window {
    --stagger: calc(var(--zuno-motion-duration-faster) / 12);
  }
  .window.entering :global(:is(.grid, .rows) > *) {
    animation: item-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter) backwards;
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(2)) {
    animation-delay: var(--stagger);
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(3)) {
    animation-delay: calc(var(--stagger) * 2);
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(4)) {
    animation-delay: calc(var(--stagger) * 3);
  }
  .window.entering :global(:is(.grid, .rows) > :nth-child(n + 5)) {
    animation-delay: calc(var(--stagger) * 4);
  }
  @keyframes item-in {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.96);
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
  .titlebar {
    flex: none;
    height: 34px;
    padding-left: 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    user-select: none;
    z-index: 50;
  }
  .title-brand {
    display: flex;
    align-items: center;
    gap: 8px;
    pointer-events: none;
  }
  .title-mark {
    width: 16px;
    height: 16px;
    border-radius: 4px;
    display: grid;
    place-items: center;
    font-size: 10px;
    font-weight: var(--zuno-font-weight-semibold);
    line-height: 1;
    color: var(--zuno-color-mark-glyph);
    background: linear-gradient(180deg, var(--zuno-color-mark-start), var(--zuno-color-mark-end));
  }
  .title-text {
    font-size: var(--zuno-font-size-caption);
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-secondary);
  }
  .win-controls {
    display: flex;
    align-items: stretch;
    height: 100%;
  }
  .win-btn {
    width: 44px;
    height: 34px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    background: none;
    color: var(--zuno-color-text-secondary);
    cursor: default;
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .win-btn:hover {
    background: var(--zuno-color-subtle-hover);
    color: var(--zuno-color-text-primary);
  }
  .win-btn:active {
    background: var(--zuno-color-subtle-pressed);
  }
  .win-btn.close:hover {
    background: var(--zuno-color-danger);
    color: var(--zuno-color-text-on-accent);
  }
  .win-btn.close:active {
    opacity: 0.9;
  }
  .win-btn:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: -2px;
  }
  .left {
    position: relative;
    box-sizing: border-box;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 24px 16px;
  }
  .vrule {
    flex: none;
    width: 1px;
    background: var(--zuno-color-stroke);
  }
  .panel-slot {
    flex: none;
    display: flex;
    background: var(--zuno-color-panel);
  }
  .panel-slot.held {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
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
      inset 0 0 0 0 var(--zuno-color-accent),
      var(--zuno-shadow-field),
      0 0 0 0 var(--zuno-color-accent-glow);
    transition:
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  /* Focused like a Windows 11 text box: a brighter field, an accent edge with a heavier bottom
     line and a soft accent glow around it. */
  .search.focused {
    background: var(--zuno-color-field-focus);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-accent),
      inset 0 -2px 0 0 var(--zuno-color-accent),
      var(--zuno-shadow-field),
      0 0 0 3px var(--zuno-color-accent-glow);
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
    grid-template-columns: repeat(auto-fill, var(--tile-w));
    gap: var(--tile-gap);
  }
  .cell {
    position: relative;
    display: flex;
    touch-action: none;
    transition: transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-spring);
  }
  /* The dragged tile follows the pointer raised on its card; the others reflow with a spring. */
  .cell.dragging {
    z-index: 5;
    transition: none;
  }
  .cell.dragging > :global(.tile) {
    transform: scale(1.06);
    filter: drop-shadow(0 8px 14px var(--zuno-color-shadow-popup));
  }
  .cell.dragging > :global(.tile)::before {
    opacity: 1;
  }
  .grid.sorting :global(.tile) {
    cursor: grabbing;
  }
  .grid.sorting .cell:not(.dragging) > :global(.tile:hover) {
    transform: none;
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
  .all-apps {
    flex: none;
    height: 34px;
    padding: 0 8px;
  }
  .all-apps.on {
    color: var(--zuno-color-text-primary);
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
  /* Personalization › Layout › Density: compact rows (Recent, All apps, search). */
  :global(:root[data-density='compact']) .rows.tight {
    gap: 0;
  }
  :global(:root[data-density='compact']) .row {
    height: 30px;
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
  /* Recent: a drawer above the footer; the grid track animates its height. The negative margin
     cancels the column gap while it is closed. */
  .recent {
    flex: none;
    margin-top: -12px;
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-exit);
  }
  .recent.open {
    grid-template-rows: 1fr;
    opacity: 1;
    transition:
      grid-template-rows var(--zuno-motion-duration-normal) var(--zuno-motion-easing-enter),
      opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .recent .clip {
    min-height: 0;
    overflow: hidden;
  }
  /* About four rows; the rest scrolls. */
  .recent .body {
    max-height: 164px;
    padding-top: 12px;
    box-sizing: border-box;
    overflow-y: auto;
  }
  footer {
    flex: none;
    height: 30px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .recent-toggle {
    margin-left: -8px;
    color: var(--zuno-color-text-secondary);
  }
  .recent-toggle .label {
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
  }
  .recent-toggle .hint {
    color: var(--zuno-color-text-tertiary);
  }
  /* Points up while closed: the list opens upward. */
  .recent-toggle .chevron {
    display: grid;
    transform: rotate(180deg);
    transition: transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-enter);
  }
  .recent-toggle .chevron.open {
    transform: none;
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
