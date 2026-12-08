<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import {
    addPath,
    addToSet,
    clearLayout,
    deleteSet,
    launchItem,
    launchSet,
    removeFromSet,
    renameSet,
    saveLayout,
    type AppView,
    type ItemLayoutView,
    type ItemView,
    type SetView,
  } from '../lib/bridge';
  import { clearLaunch, isFinished, launchProgress } from '../lib/hub.svelte';
  import { dim, shift, unfold } from '../lib/motion';
  import { arrowDirections, moveFocus } from '../lib/nav';
  import { t } from '../lib/i18n.svelte';
  import AppIcon from './AppIcon.svelte';
  import ContextMenu, { type MenuEntry } from './ContextMenu.svelte';
  import Glyph from './Glyph.svelte';
  import Tile, { type TileStatus } from './Tile.svelte';

  let {
    set,
    apps,
    onclose,
    onerror,
    renameOnOpen = false,
    inset = 0,
  }: {
    set: SetView;
    apps: AppView[];
    onclose: () => void;
    onerror: (name: string) => void;
    renameOnOpen?: boolean;
    /** Width on the right of the window the popup stays clear of (the widgets area). */
    inset?: number;
  } = $props();

  let root: HTMLDivElement;

  // Kept from the opening: on close the parent has already dropped `set`.
  const tileId = untrack(() => set.id);
  /** The set's folder tile on screen: the popup unfolds out of it and folds back into it. */
  function tileRect(): DOMRect | null {
    for (const el of document.querySelectorAll(`[data-set-tile="${CSS.escape(tileId)}"]`)) {
      const rect = el.getBoundingClientRect();
      if (rect.width && rect.bottom > 0 && rect.top < window.innerHeight) return rect;
    }
    return null;
  }
  const windowRadius = () =>
    Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--zuno-radius-window')) || 0;
  let titleInput = $state<HTMLInputElement>();
  let renaming = $state(false);
  let draft = $state('');
  let picking = $state(false);
  let pickQuery = $state('');
  let editing = $state(false);
  let saveNote = $state('');
  let menu = $state<{ x: number; y: number; entries: MenuEntry[] }>();

  const count = $derived(set.items.length === 1 ? t('set.items.one') : t('set.items', { count: set.items.length }));
  const progress = $derived(launchProgress(set.id));
  const launching = $derived(!!progress && !isFinished(progress));
  const layoutOf = $derived(new Map(set.layout.map((l) => [l.itemId, l])));

  // While (and after) a launch: how many items are ready; otherwise the item count and layout.
  const subtitle = $derived.by(() => {
    if (progress) {
      const entries = set.items.flatMap((i) => progress[i.id] ?? []);
      const values = { done: entries.filter((p) => p.stage === 'done' && p.outcome !== 'failed').length, total: entries.length };
      const failed = entries.filter((p) => p.outcome === 'failed').length;
      if (launching) return t('set.launching', values);
      return failed ? t('set.launched.failed', { ...values, failed }) : t('set.launched', values);
    }
    const monitors = set.layoutMonitors;
    if (monitors === 0) return count;
    return `${count} · ${monitors === 1 ? t('set.layout.saved.one') : t('set.layout.saved', { count: monitors })}`;
  });

  function statusOf(itemId: string): TileStatus | undefined {
    const p = progress?.[itemId];
    if (!p) return undefined;
    if (p.stage !== 'done') return { kind: 'busy', label: t(`launch.${p.stage}`) };
    if (p.outcome === 'failed') return { kind: 'failed', label: t(`launch.failure.${p.failure ?? 'launchFailed'}`) };
    return { kind: 'done', label: t(`launch.${p.outcome}`) };
  }

  function layoutMeta(layout: ItemLayoutView | undefined): string {
    if (!layout) return t('layout.notSaved');
    const where = layout.monitor ? t('layout.monitor', { index: layout.monitor }) : t('layout.monitorMissing');
    const size = layout.maximized ? t('layout.maximized') : t('layout.size', { width: layout.width, height: layout.height });
    return `${where} · ${size}`;
  }

  async function save() {
    try {
      saveNote = t('layout.savedCount', await saveLayout(set.id));
    } catch {
      onerror(set.name);
    }
  }
  const inSet = $derived(new Set(set.items.map((i) => i.id)));
  const candidates = $derived.by(() => {
    const q = pickQuery.trim().toLowerCase();
    return apps
      .filter((a) => !inSet.has(a.id) && a.name.toLowerCase().includes(q))
      .sort(
        (a, b) =>
          b.launchCount - a.launchCount ||
          b.lastUsedAt - a.lastUsedAt ||
          (q ? Number(b.name.toLowerCase().startsWith(q)) - Number(a.name.toLowerCase().startsWith(q)) : 0) ||
          a.name.localeCompare(b.name),
      )
      .slice(0, 80);
  });

  onMount(() => {
    // Results of a launch that finished while the set was closed are stale.
    if (isFinished(launchProgress(set.id))) clearLaunch(set.id);
    if (renameOnOpen) startRename();
    else root.querySelector<HTMLElement>('[data-nav]')?.focus();
    // Results of a finished launch show until the set is closed.
    return () => {
      if (isFinished(launchProgress(set.id))) clearLaunch(set.id);
    };
  });

  async function startRename() {
    draft = set.name;
    renaming = true;
    await tick();
    titleInput?.select();
  }

  function commitRename() {
    if (!renaming) return;
    renaming = false;
    const name = draft.trim();
    if (name && name !== set.name) renameSet(set.id, name);
  }

  async function launch(item: ItemView) {
    try {
      await launchItem(item.id);
    } catch {
      onerror(item.name);
    }
  }

  async function launchAll() {
    if (progress && isFinished(progress)) clearLaunch(set.id);
    try {
      await launchSet(set.id);
    } catch {
      onerror(set.name);
    }
  }

  function itemMenu(item: ItemView, event: MouseEvent | KeyboardEvent, anchor: HTMLElement) {
    const rect = anchor.getBoundingClientRect();
    menu = {
      x: event instanceof MouseEvent ? event.clientX : rect.left + 8,
      y: event instanceof MouseEvent ? event.clientY : rect.bottom - 8,
      entries: [
        { label: t('menu.open'), run: () => launch(item) },
        { label: t('menu.removeFromSet'), run: () => removeFromSet(set.id, item.id), separated: true },
      ],
    };
  }

  function moreMenu(anchor: HTMLElement) {
    const rect = anchor.getBoundingClientRect();
    menu = {
      x: rect.left,
      y: rect.bottom + 4,
      entries: [
        {
          label: t('menu.deleteSet'),
          danger: true,
          run: () => {
            deleteSet(set.id);
            onclose();
          },
        },
      ],
    };
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.target instanceof HTMLInputElement) return;
    const direction = arrowDirections[e.key];
    if (direction && moveFocus(root, direction)) e.preventDefault();
  }

  // Capture phase on the window: Esc closes the innermost layer first.
  function onwindowkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || menu) return;
    e.preventDefault();
    if (renaming) renaming = false;
    else if (picking) picking = false;
    else if (editing) editing = false;
    else onclose();
  }
</script>

<svelte:window onkeydowncapture={onwindowkeydown} />

<div
  class="scrim"
  role="presentation"
  style:padding-right="{inset}px"
  in:dim|global={{ size: 'normal', ease: 'enter', blur: 4 }}
  out:dim|global={{ size: 'fast', ease: 'exit', blur: 4 }}
  onpointerdown={(e) => e.target === e.currentTarget && onclose()}
>
  <div
    class="popup"
    in:unfold|global={{ size: 'normal', ease: 'enter', from: tileRect, radius: windowRadius() }}
    out:unfold|global={{ size: 'fast', ease: 'exit', from: tileRect, radius: windowRadius() }}
    role="dialog"
    aria-modal="true"
    aria-label={set.name}
    tabindex="-1"
    bind:this={root}
    {onkeydown}
  >
    <div class="title">
      <!-- Display and edit share one box (same font, padding and border): no layout shift. -->
      {#if renaming}
        <input
          class="name editing"
          bind:this={titleInput}
          bind:value={draft}
          aria-label={t('set.rename')}
          maxlength="40"
          onblur={commitRename}
          onkeydown={(e) => {
            if (e.key === 'Enter') commitRename();
            e.stopPropagation();
          }}
        />
      {:else}
        <h2>
          <button class="name" title={t('set.rename')} aria-label={t('set.renameNamed', { name: set.name })} onclick={startRename}>
            {set.name}
          </button>
        </h2>
      {/if}
      <p>{subtitle}</p>
    </div>

    {#if picking}
      <div class="picker" in:shift={{ size: 'fast', ease: 'bounce', dy: 8 }}>
        <div class="picker-bar">
          <button class="icon-btn" aria-label={t('picker.back')} title={t('picker.back')} onclick={() => (picking = false)}>
            <Glyph name="chevronLeft" size={16} />
          </button>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            class="search"
            placeholder={t('picker.search')}
            aria-label={t('picker.search')}
            bind:value={pickQuery}
            autofocus
          />
        </div>
        <div class="picker-list">
          {#each candidates as app (app.id)}
            <button class="row" data-nav onclick={() => addToSet(set.id, app.id)}>
              <AppIcon kind="app" icon={app.icon} size={20} />
              <span>{app.name}</span>
              <Glyph name="plus" size={14} />
            </button>
          {:else}
            <p class="empty">{t('picker.empty')}</p>
          {/each}
        </div>
        <div class="picker-actions">
          <button class="btn" onclick={() => addPath('folder', { to: 'set', setId: set.id })}>
            <Glyph name="folder" size={14} />{t('picker.addFolder')}
          </button>
          <button class="btn" onclick={() => addPath('script', { to: 'set', setId: set.id })}>
            <Glyph name="script" size={14} />{t('picker.addScript')}
          </button>
        </div>
      </div>
    {:else if editing}
      <div class="picker" in:shift={{ size: 'fast', ease: 'bounce', dy: 8 }}>
        <div class="picker-bar">
          <button
            class="icon-btn"
            data-nav
            aria-label={t('layout.back')}
            title={t('layout.back')}
            onclick={() => ((editing = false), (saveNote = ''))}
          >
            <Glyph name="chevronLeft" size={16} />
          </button>
          <span class="panel-title">{t('layout.title')}</span>
        </div>
        <div class="picker-list">
          {#each set.items as item (item.id)}
            {@const layout = layoutOf.get(item.id)}
            <div class="row layout-row">
              <AppIcon kind={item.kind} icon={item.icon} size={20} />
              <span>{item.name}</span>
              <span class="meta" class:unset={!layout}>{layoutMeta(layout)}</span>
              {#if layout}
                <button
                  class="icon-btn small"
                  data-nav
                  aria-label={t('layout.clear')}
                  title={t('layout.clear')}
                  onclick={() => clearLayout(set.id, item.id)}
                >
                  <Glyph name="close" size={12} />
                </button>
              {/if}
            </div>
          {/each}
        </div>
        <p class="hint" role="status">{saveNote || t('layout.hint')}</p>
        <div class="picker-actions">
          <button class="btn primary" data-nav disabled={set.items.length === 0} onclick={save}>
            <Glyph name="layout" size={14} />{t('layout.save')}
          </button>
        </div>
      </div>
    {:else}
      <div class="grid">
        {#each set.items as item (item.id)}
          <Tile
            {item}
            width={100}
            height={80}
            iconSize={30}
            status={statusOf(item.id)}
            onopen={() => launch(item)}
            oncontext={(e, a) => itemMenu(item, e, a)}
          />
        {/each}
        <button
          class="add"
          data-nav
          title={t('set.add')}
          aria-label={t('set.add')}
          onclick={() => ((pickQuery = ''), (picking = true))}
        >
          <span class="plus"><Glyph name="plus" size={36} /></span>
        </button>
      </div>

      <div class="actions">
        <button class="btn primary" data-nav disabled={set.items.length === 0 || launching} onclick={launchAll}>
          <Glyph name="play" size={14} />{t('set.launch')}
        </button>
        <button class="btn" data-nav disabled={set.items.length === 0} onclick={() => (editing = true)}>
          <Glyph name="layout" size={14} />{t('set.editLayout')}
        </button>
        <button
          class="btn square"
          data-nav
          aria-label={t('set.more')}
          title={t('set.more')}
          onclick={(e) => moreMenu(e.currentTarget)}
        >
          <Glyph name="more" size={14} />
        </button>
      </div>
    {/if}
  </div>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} entries={menu.entries} onclose={() => (menu = undefined)} />
{/if}

<style>
  .scrim {
    position: absolute;
    inset: 0;
    z-index: 20;
    box-sizing: border-box;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 32px;
    background: var(--zuno-color-scrim);
    backdrop-filter: blur(4px);
    border-radius: var(--zuno-radius-window);
  }
  .popup {
    box-sizing: border-box;
    width: 480px;
    max-height: calc(100% - 32px);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 24px;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 6px 20px var(--zuno-color-shadow-popup);
  }
  .title {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    width: 100%;
    text-align: center;
  }
  h2 {
    display: flex;
    justify-content: center;
    max-width: 100%;
    margin: 0;
    font: inherit;
  }
  /* The title box: the button and the input below are pixel-identical in size and type. */
  .name {
    box-sizing: border-box;
    display: block;
    max-width: 100%;
    height: 34px;
    padding: 0 10px;
    font: inherit;
    font-size: var(--zuno-font-size-subtitle);
    font-weight: var(--zuno-font-weight-semibold);
    line-height: 32px;
    text-align: center;
    color: var(--zuno-color-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: text;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--zuno-radius-control);
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  button.name:hover {
    background: var(--zuno-color-subtle-hover);
  }
  button.name:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: -1px;
  }
  .name.editing {
    width: 280px;
    background: var(--zuno-color-card-solid);
    border-color: var(--zuno-color-stroke-strong);
    border-bottom-color: var(--zuno-color-accent);
    outline: none;
  }
  .title p {
    margin: 0;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
  }
  input {
    box-sizing: border-box;
    padding: 4px 8px;
    font: inherit;
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-card-solid);
    border: 1px solid var(--zuno-color-stroke-strong);
    border-bottom-color: var(--zuno-color-accent);
    border-radius: var(--zuno-radius-control);
    outline: none;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, 100px);
    grid-auto-rows: 80px;
    gap: 4px;
    overflow-y: auto;
    max-height: 176px;
  }
  .add {
    display: grid;
    place-items: center;
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .plus {
    display: grid;
    transition:
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .add:hover {
    color: var(--zuno-color-text-primary);
    background: var(--zuno-color-card);
  }
  .add:hover .plus {
    transform: scale(1.08);
  }
  .add:active {
    transform: scale(0.95);
  }
  .add:focus-visible {
    outline: 0;
    background: var(--zuno-color-card-solid);
    box-shadow: inset 0 0 0 1px var(--zuno-color-text-primary);
  }
  .actions,
  .picker-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .btn {
    height: 32px;
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 14px;
    font: inherit;
    font-size: var(--zuno-font-size-control);
    color: var(--zuno-color-text-primary);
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
  .btn:hover:not(:disabled) {
    background: var(--zuno-color-card-top);
    transform: translateY(-1px);
  }
  .btn:active:not(:disabled) {
    transform: scale(0.95);
  }
  .btn.square {
    width: 32px;
    padding: 0;
  }
  .btn.primary {
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-on-accent);
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    box-shadow: var(--zuno-shadow-toggle);
  }
  .btn.primary:hover:not(:disabled) {
    background: linear-gradient(var(--zuno-color-accent-top), var(--zuno-color-accent-bottom));
    filter: brightness(1.08);
  }
  .btn:disabled {
    opacity: 0.45;
  }
  .btn:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 2px;
  }
  .picker {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    min-height: 0;
  }
  .picker-bar {
    width: 100%;
    display: flex;
    gap: 8px;
  }
  .search {
    flex: 1;
    height: 32px;
  }
  .icon-btn {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    color: var(--zuno-color-text-primary);
    background: none;
    border: 1px solid transparent;
    border-radius: var(--zuno-radius-control);
  }
  .icon-btn:hover {
    background: var(--zuno-color-card);
  }
  .picker-list {
    width: 100%;
    height: 150px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-primary);
    text-align: left;
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    content-visibility: auto;
    contain-intrinsic-size: auto 28px;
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
  .row:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: -2px;
  }
  .panel-title {
    flex: 1;
    align-self: center;
    font-size: var(--zuno-font-size-control);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .layout-row {
    min-height: 32px;
    box-sizing: border-box;
  }
  .layout-row:hover {
    background: none;
  }
  .row .meta {
    flex: none;
    color: var(--zuno-color-text-secondary);
  }
  .meta.unset {
    color: var(--zuno-color-text-tertiary);
  }
  .icon-btn.small {
    width: 24px;
    height: 24px;
    flex: none;
    color: var(--zuno-color-text-secondary);
  }
  .icon-btn.small:hover {
    color: var(--zuno-color-text-primary);
  }
  .icon-btn:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
  }
  .hint {
    margin: 0;
    max-width: 100%;
    text-align: center;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
  }
  .empty {
    margin: 12px;
    text-align: center;
    color: var(--zuno-color-text-tertiary);
    font-size: var(--zuno-font-size-caption);
  }
</style>
