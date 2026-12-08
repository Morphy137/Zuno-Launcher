<script lang="ts">
  import { untrack } from 'svelte';
  import { flip } from 'svelte/animate';
  import {
    addWidget,
    moveWidget,
    removeWidget,
    type SubscriptionView,
    type WidgetKind,
    type WidgetView,
  } from '../lib/bridge';
  import { currentMedia } from '../lib/hub.svelte';
  import { t } from '../lib/i18n.svelte';
  import type { GlyphName } from '../lib/icons';
  import { duration, easing, flyout, pop, shift } from '../lib/motion';
  import { VerticalSort } from '../lib/sortable.svelte';
  import type { MenuEntry } from './ContextMenu.svelte';
  import Glyph from './Glyph.svelte';
  import MediaWidget from './widgets/MediaWidget.svelte';
  import RunningSetsWidget from './widgets/RunningSetsWidget.svelte';
  import SubscriptionsWidget from './widgets/SubscriptionsWidget.svelte';
  import WidgetCard from './widgets/WidgetCard.svelte';
  import { artUrl } from './widgets/media';
  import { renewalHint, renewalLabel } from './widgets/subscriptions';

  let {
    collapsed,
    widgets,
    ontoggle,
    onmenu,
    onopenset,
    onedit,
  }: {
    collapsed: boolean;
    widgets: WidgetView[];
    /** Expand the panel or fold it into the icon rail. */
    ontoggle: (collapsed: boolean) => void;
    onmenu: (x: number, y: number, entries: MenuEntry[]) => void;
    onopenset: (setId: string) => void;
    onedit: (entry: SubscriptionView | null) => void;
  } = $props();

  /** Registry as the add-widget picker lists it. */
  const registry: { kind: WidgetKind; glyph: GlyphName }[] = [
    { kind: 'media', glyph: 'music' },
    { kind: 'runningSets', glyph: 'layers' },
    { kind: 'subscriptions', glyph: 'calendar' },
  ];

  let picker = $state(false);
  let panel: HTMLElement;

  const media = $derived(currentMedia());
  const added = $derived(new Set(widgets.map((w) => w.kind)));
  const label = (kind: WidgetKind) => t(`widgets.kind.${kind}`);

  function cardMenu(kind: WidgetKind, event: MouseEvent | KeyboardEvent, anchor: HTMLElement) {
    if (sort.active) return;
    const rect = anchor.getBoundingClientRect();
    const point =
      event instanceof MouseEvent && event.type === 'contextmenu'
        ? { x: event.clientX, y: event.clientY }
        : { x: rect.left, y: rect.bottom + 4 };
    const entries: MenuEntry[] = [{ label: t('widgets.remove'), danger: true, run: () => removeWidget(kind) }];
    onmenu(point.x, point.y, entries);
  }

  // ---- Drag to reorder (the panel's cards and the rail's icons) ---------------------------------

  const sort = new VerticalSort(
    () => widgets.map((w) => w.kind),
    (kind, to) => moveWidget(kind as WidgetKind, to),
  );
  const shown = $derived(sort.shown(widgets, (w) => w.kind));
  let list = $state<HTMLElement>();

  // A pushed state replaces the provisional order (the saved one, or a change made elsewhere).
  $effect(() => {
    void widgets;
    untrack(() => sort.settle());
  });

  /** Alt+Up / Alt+Down move the focused widget: the keyboard alternative to dragging. */
  function moveByKey(e: KeyboardEvent) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    const kind = (e.target as HTMLElement).closest<HTMLElement>('[data-sort-key]')?.dataset.sortKey as WidgetKind;
    if (!kind) return;
    e.preventDefault();
    e.stopPropagation();
    const index = widgets.findIndex((w) => w.kind === kind);
    const to = index + (e.key === 'ArrowUp' ? -1 : 1);
    if (index >= 0 && to >= 0 && to < widgets.length) moveWidget(kind, to);
  }

  const sortHandlers = {
    onpointermove: (e: PointerEvent) => list && sort.move(e, list),
    onpointerup: (e: PointerEvent) => sort.end(e),
    onpointercancel: (e: PointerEvent) => sort.end(e),
    onclickcapture: (e: MouseEvent) => sort.swallowClick(e),
    onkeydown: moveByKey,
  };

  function add(kind: WidgetKind) {
    picker = false;
    addWidget(kind);
  }

  /** Live one-line hint of a widget in the icon rail. */
  function railHint(widget: WidgetView): string {
    switch (widget.kind) {
      case 'media':
        return media ? [media.title, media.artist].filter(Boolean).join(' — ') : t('widgets.media.idle');
      case 'runningSets':
        return widget.sets.length === 0
          ? t('widgets.running.none')
          : widget.sets
              .map((s) => `${t('widgets.running.name', { name: s.name })} · ${t('widgets.running.detail', { open: s.open, total: s.total })}`)
              .join('\n');
      case 'subscriptions': {
        const next = widget.entries[0];
        return next ? `${next.name} · ${renewalLabel(next.days)}` : t('widgets.subscriptions.none');
      }
    }
  }

  const flipParams = (kind: WidgetKind) => ({
    duration: sort.isDragging(kind) ? 0 : duration('normal'),
    easing: easing('spring'),
  });
  const lift = (kind: WidgetKind) => {
    const y = sort.offset(kind, list);
    return y === null ? null : `translateY(${y}px)`;
  };
</script>

<svelte:window
  onpointerdown={(e) => picker && !panel.querySelector('.picker')?.contains(e.target as Node) && (picker = false)}
  onkeydowncapture={(e) => {
    if (picker && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      picker = false;
    }
  }}
/>

<aside class="widgets" class:collapsed data-tauri-drag-region bind:this={panel}>
  <header data-tauri-drag-region>
    {#if !collapsed}
      <h2 in:shift={{ size: 'fast', ease: 'enter', dx: 8 }}>{t('widgets.title')}</h2>
      <button
        class="icon"
        class:on={picker}
        data-nav
        title={t('widgets.add')}
        aria-label={t('widgets.add')}
        aria-haspopup="dialog"
        aria-expanded={picker}
        in:shift={{ size: 'fast', ease: 'enter', dx: 8 }}
        onpointerdown={(e) => picker && e.stopPropagation()}
        onclick={() => (picker = !picker)}
      >
        <Glyph name="plus" size={16} on={picker} />
      </button>
    {/if}
    <button
      class="toggle-btn"
      data-nav
      title={t(collapsed ? 'widgets.expand' : 'widgets.collapse')}
      aria-label={t(collapsed ? 'widgets.expand' : 'widgets.collapse')}
      onclick={() => {
        picker = false;
        ontoggle(!collapsed);
      }}
    >
      <span class="arrow" class:collapsed>
        <Glyph name="chevronLeft" size={14} />
      </span>
    </button>
  </header>

  {#if collapsed}
    <div
      class="rail"
      role="list"
      aria-label={t('widgets.title')}
      class:sorting={sort.active}
      bind:this={list}
      {...sortHandlers}
    >
      {#each shown as widget (widget.kind)}
        <div
          class="rail-slot"
          role="listitem"
          class:dragging={sort.isDragging(widget.kind)}
          data-sort-key={widget.kind}
          animate:flip={flipParams(widget.kind)}
          onpointerdown={(e) => list && sort.start(e, widget.kind, list)}
        >
        <button
          class="rail-icon"
          data-nav
          title={sort.active ? null : `${label(widget.kind)}\n${railHint(widget)}`}
          aria-label={`${label(widget.kind)}: ${railHint(widget)}`}
          style:transform={lift(widget.kind)}
          onclick={() => ontoggle(false)}
        >
          {#if widget.kind === 'media'}
            {#if media?.art}
              <img class="cover" src={artUrl(media.art)} alt="" draggable="false" />
            {:else}
              <Glyph name="music" size={16} on={!!media?.playing} />
            {/if}
            {#if media?.playing}<span class="pulse" aria-hidden="true"></span>{/if}
          {:else if widget.kind === 'runningSets'}
            <span class="dot" class:live={widget.sets.length > 0}></span>
            {#if widget.sets.length > 1}<span class="badge">{widget.sets.length}</span>{/if}
          {:else}
            <Glyph name="calendar" size={16} on={!!widget.entries[0] && widget.entries[0].days <= 3} />
            {#if widget.entries[0]}<span class="badge">{renewalHint(widget.entries[0].days)}</span>{/if}
          {/if}
        </button>
        </div>
      {/each}
    </div>
  {:else}
    <div
      class="body"
      role="list"
      aria-label={t('widgets.title')}
      class:sorting={sort.active}
      bind:this={list}
      in:shift={{ size: 'fast', ease: 'enter', dx: 10 }}
      {...sortHandlers}
    >
      {#each shown as widget (widget.kind)}
        <div
          class="slot"
          role="listitem"
          class:dragging={sort.isDragging(widget.kind)}
          data-sort-key={widget.kind}
          animate:flip={flipParams(widget.kind)}
          in:pop={{ size: 'normal', ease: 'bounce', start: 0.94 }}
          onpointerdown={(e) => list && sort.start(e, widget.kind, list)}
        >
          <div class="lift" style:transform={lift(widget.kind)}>
          <WidgetCard label={label(widget.kind)} onmenu={(e, a) => cardMenu(widget.kind, e, a)}>
            {#if widget.kind === 'media'}
              <MediaWidget {media} />
            {:else if widget.kind === 'runningSets'}
              <RunningSetsWidget sets={widget.sets} onopen={onopenset} />
            {:else}
              <SubscriptionsWidget entries={widget.entries} {onedit} />
            {/if}
          </WidgetCard>
          </div>
        </div>
      {:else}
        <button class="placeholder" data-nav onclick={() => (picker = true)}>
          <Glyph name="plus" size={24} />
          <span>{t('widgets.none')}</span>
        </button>
      {/each}
    </div>
  {/if}

  {#if picker && !collapsed}
    <div
      class="picker"
      role="dialog"
      aria-label={t('widgets.add')}
      in:flyout={{ size: 'fast', ease: 'enter', from: 'top' }}
      out:flyout={{ size: 'faster', ease: 'exit', from: 'top' }}
    >
      <div class="picker-title">{t('widgets.add')}</div>
      {#each registry as entry (entry.kind)}
        <button class="pick" data-nav disabled={added.has(entry.kind)} onclick={() => add(entry.kind)}>
          <span class="pick-glyph"><Glyph name={entry.glyph} size={18} on={!added.has(entry.kind)} /></span>
          <span class="pick-text">
            <span class="pick-name">{label(entry.kind)}</span>
            <span class="pick-desc">{t(`widgets.kind.${entry.kind}.desc`)}</span>
          </span>
          <span class="pick-trail">
            <Glyph name={added.has(entry.kind) ? 'check' : 'plus'} size={14} />
          </span>
        </button>
      {/each}
    </div>
  {/if}
</aside>

<style>
  .widgets {
    position: relative;
    box-sizing: border-box;
    flex: none;
    width: 280px;
    min-width: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 23px 16px 18px;
    background: var(--zuno-color-panel);
  }
  .widgets.collapsed {
    width: 80px;
    padding: 12px 23px 16px 23px;
  }
  header {
    flex: none;
    height: 34px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--zuno-font-size-body);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .icon,
  .toggle-btn {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-glyph);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .toggle-btn {
    margin-left: auto;
    color: var(--zuno-color-text-secondary);
  }
  .arrow {
    display: grid;
    transition: transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-spring);
  }
  /* Expanded: chevronLeft (<) collapses left. Collapsed: rotated 180 deg (>) expands right. */
  .arrow.collapsed {
    transform: rotate(180deg);
  }
  .icon:hover,
  .toggle-btn:hover {
    background: var(--zuno-color-subtle-hover);
    transform: scale(1.08);
  }
  .icon:active,
  .toggle-btn:active {
    transform: scale(0.92);
  }
  .icon.on {
    background: var(--zuno-color-card);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-stroke),
      var(--zuno-shadow-card);
  }
  .icon:focus-visible,
  .toggle-btn:focus-visible,
  .rail-icon:focus-visible,
  .pick:focus-visible,
  .placeholder:focus-visible {
    outline: 2px solid var(--zuno-color-accent);
    outline-offset: 1px;
  }
  /* Cards scroll inside the panel; the scrollbar stays out of the way. */
  .body {
    flex: 1;
    min-height: 0;
    min-width: 239px;
    margin: -4px -6px -16px;
    padding: 4px 6px 16px;
    overflow-y: auto;
    scrollbar-width: none;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .body,
  .rail {
    position: relative;
  }
  .slot,
  .rail-slot {
    position: relative;
    flex: none;
    touch-action: none;
  }
  /* Drag to reorder: the dragged card follows the pointer raised; its slot stays in the list as the
     drop indicator while the others reflow with the spring token. */
  .slot.dragging,
  .rail-slot.dragging {
    z-index: 5;
  }
  .slot.dragging::before,
  .rail-slot.dragging::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 8px;
    background: var(--zuno-color-accent-glow);
    box-shadow: inset 0 0 0 1.5px var(--zuno-color-accent);
    opacity: 0.7;
    animation: drop-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .rail-slot.dragging::before {
    border-radius: 50%;
  }
  @keyframes drop-in {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
  /* Card tints are see-through; the lifted card covers what it passes over. */
  .slot.dragging > .lift > :global(.card) {
    background:
      linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom)),
      var(--zuno-color-card-solid);
  }
  .slot.dragging > .lift {
    position: relative;
    scale: 1.03;
    filter: drop-shadow(0 10px 16px var(--zuno-color-shadow-popup));
    transition: scale var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .rail-slot.dragging > .rail-icon {
    background:
      linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom)),
      var(--zuno-color-card-solid);
    scale: 1.12;
    filter: drop-shadow(0 6px 10px var(--zuno-color-shadow-popup));
    transition: scale var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .sorting,
  .sorting :global(*) {
    cursor: grabbing;
  }
  .sorting .slot:not(.dragging) :global(*),
  .sorting .rail-slot:not(.dragging) > .rail-icon {
    pointer-events: none;
  }
  .rail-slot {
    display: grid;
  }
  .placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 20px 12px;
    font: inherit;
    font-size: var(--zuno-font-size-caption);
    color: var(--zuno-color-text-secondary);
    background: none;
    border: 0;
    border-radius: 8px;
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke-strong);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .placeholder:hover {
    background: var(--zuno-color-subtle-hover);
    transform: translateY(-1px);
  }
  /* V4 rail: one round live icon per widget. */
  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }
  .rail-icon {
    position: relative;
    flex: none;
    width: 34px;
    height: 34px;
    display: grid;
    place-items: center;
    padding: 0;
    color: var(--zuno-color-glyph);
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    border: 0;
    border-radius: 50%;
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
    animation: rail-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce) backwards;
    transition: transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .rail-slot:nth-child(2) > .rail-icon {
    animation-delay: 30ms;
  }
  .rail-slot:nth-child(n + 3) > .rail-icon {
    animation-delay: 60ms;
  }
  @keyframes rail-in {
    from {
      opacity: 0;
      transform: scale(0.7);
    }
  }
  .rail-icon:hover {
    transform: scale(1.1);
  }
  .rail-icon:active {
    transform: scale(0.92);
  }
  .cover {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .pulse {
    position: absolute;
    right: -1px;
    bottom: -1px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--zuno-color-accent);
    box-shadow:
      0 0 0 2px var(--zuno-color-panel),
      0 0 6px var(--zuno-color-accent-glow);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 5px;
    background: var(--zuno-color-text-tertiary);
  }
  .dot.live {
    background: var(--zuno-color-success);
    box-shadow: var(--zuno-shadow-success);
  }
  .badge {
    position: absolute;
    right: -6px;
    bottom: -4px;
    min-width: 16px;
    height: 16px;
    box-sizing: border-box;
    padding: 0 4px;
    display: grid;
    place-items: center;
    font-size: 10px;
    font-weight: var(--zuno-font-weight-semibold);
    line-height: 1;
    color: var(--zuno-color-text-on-accent);
    background: var(--zuno-color-accent);
    border-radius: 8px;
    box-shadow: 0 0 0 2px var(--zuno-color-panel);
  }
  /* Add-widget picker: a flyout under the + button. */
  .picker {
    position: absolute;
    top: 50px;
    right: 14px;
    z-index: 15;
    width: 244px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px;
    transform-origin: top right;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-window);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 4px 14px var(--zuno-color-shadow-popup);
  }
  .picker-title {
    padding: 4px 8px 6px;
    font-size: var(--zuno-font-size-small);
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-secondary);
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px;
    font: inherit;
    text-align: left;
    color: var(--zuno-color-text-primary);
    background: none;
    border: 0;
    border-radius: var(--zuno-radius-control);
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .pick:hover:not(:disabled) {
    background: var(--zuno-color-card-solid);
    transform: translateX(2px);
  }
  .pick:active:not(:disabled) {
    transform: scale(0.97);
  }
  .pick:disabled {
    cursor: default;
  }
  .pick:disabled .pick-glyph,
  .pick:disabled .pick-text {
    opacity: 0.55;
  }
  .pick-glyph {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    color: var(--zuno-color-glyph);
    background: var(--zuno-color-card);
    border-radius: var(--zuno-radius-control);
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke);
  }
  .pick-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .pick-name {
    font-size: var(--zuno-font-size-caption);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .pick-desc {
    font-size: var(--zuno-font-size-small);
    color: var(--zuno-color-text-secondary);
  }
  .pick-trail {
    display: grid;
    color: var(--zuno-color-text-tertiary);
  }
  .pick:not(:disabled):hover .pick-trail {
    color: var(--zuno-color-text-primary);
  }
</style>
