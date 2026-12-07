<script lang="ts">
  import { onMount, tick } from 'svelte';
  import AppIcon from './components/AppIcon.svelte';
  import Glyph from './components/Glyph.svelte';
  import { bootData } from './lib/boot';
  import {
    activateItem,
    collapsed,
    dockMode,
    initialView,
    launchSet,
    mediaCommand,
    onDockGeometry,
    onDockMode,
    onDockState,
    openMain,
    reportPointer,
    reportShape,
    switchSection,
    type DockMode,
    type DockView,
    type NotchSpec,
  } from './lib/dock';
  import { t } from './lib/i18n.svelte';

  interface TooltipData {
    id: string;
    label: string;
    sub?: string;
    live?: boolean;
    anchorX: number;
  }

  /** Shape constants; the body height follows the real taskbar and can change at run time. */
  let geo = $state(bootData().dock!);
  const base = 'http://zuno-icon.localhost/';
  const tooltipTop = $derived(geo.height + 10);
  const TOOLTIP_DELAY_MS = 100;
  const TOOLTIP_MARGIN = 12;

  /** Fixed slot layout metrics for zero-reflow fisheye magnification. */
  const SLOT_WIDTH = 38;
  const SLOT_GAP = 6;
  const SLOT_STEP = SLOT_WIDTH + SLOT_GAP;
  const MAG_RADIUS = 96;

  let view = $state<DockView>(initialView() ?? { sections: [], active: 0, media: null, animations: true });
  let mode = $state<DockMode>('hidden');
  /** Shape is at rest: the native shadow may show under it. */
  let settled = $state(false);
  let rowWidth = $state(0);
  /** Old width kept clickable while a narrower section animates in. */
  let unionWidth = $state(0);

  /** Active hover / focus state (zero cost when pointer is away). */
  let hoveredId = $state<string | null>(null);
  let hoppingId = $state<string | null>(null);
  let appsPointerX = $state<number | null>(null);
  let appsOriginLeft = 0;

  /** Unified custom dock tooltip state. */
  let tip = $state<TooltipData | null>(null);
  let tipVisible = $state(false);
  let tipWidth = $state(120);

  let rowEl: HTMLDivElement;
  let appsEl = $state<HTMLDivElement>();
  let tooltipEl = $state<HTMLDivElement>();

  const section = $derived(view.sections[view.active] ?? view.sections[0]);
  const fullSpec = $derived<NotchSpec>({
    width: rowWidth + 2 * geo.shoulder,
    height: geo.height,
    shoulder: geo.shoulder,
    corner: geo.corner,
  });
  /** What the surface is shaped like now; CSS transitions morph between the notch and the dock. */
  const surface = $derived(mode === 'expanded' ? fullSpec : geo.notch);

  const tipLeft = $derived.by(() => {
    if (!tip) return 0;
    const maxLeft = Math.max(TOOLTIP_MARGIN, window.innerWidth - tipWidth - TOOLTIP_MARGIN);
    return Math.round(Math.min(maxLeft, Math.max(TOOLTIP_MARGIN, tip.anchorX - tipWidth / 2)));
  });

  /** Centred left edge of a shape `width` wide (widths are even, so it lands on a whole pixel). */
  function leftOf(width: number): number {
    const dpr = window.devicePixelRatio;
    return Math.round(((window.innerWidth - width) / 2) * dpr) / dpr;
  }

  /** Content widths are rounded up to even px so the centred shape sits on whole pixels. */
  const even = (w: number) => Math.ceil(w / 2) * 2;

  const motion = (name: string) =>
    getComputedStyle(document.documentElement).getPropertyValue(`--zuno-motion-${name}`).trim();
  const ms = (name: string) => (view.animations ? parseFloat(motion(`duration-${name}`)) : 0);

  function slotMag(index: number): { scale: number; dx: number; dy: number; glow: number } {
    if (!view.animations || appsPointerX === null) {
      return { scale: 1, dx: 0, dy: 0, glow: 0 };
    }
    const center = index * SLOT_STEP + SLOT_WIDTH / 2;
    const delta = center - appsPointerX;
    const dist = Math.abs(delta);
    if (dist >= MAG_RADIUS) {
      return { scale: 1, dx: 0, dy: 0, glow: 0 };
    }
    const cos = Math.cos((dist / MAG_RADIUS) * (Math.PI / 2));
    const influence = cos * cos;
    const scale = 1 + 0.34 * influence;
    const dy = 2.5 * influence;
    const dx = dist > 1 ? Math.sign(delta) * 4.5 * Math.sin((dist / MAG_RADIUS) * Math.PI) : 0;
    return { scale, dx, dy, glow: influence };
  }

  // ---- Shape reports: Rust clips hit-testing to them and paints the shadow ---------------------

  $effect(() => {
    if (!rowWidth) return;
    const width = Math.max(fullSpec.width, unionWidth);
    const active = mode === 'expanded';
    let extra = null;
    if (active && tipVisible && tip) {
      const h = tooltipEl?.getBoundingClientRect().height || 28;
      // Generous room for tooltip shadow and smooth horizontal glide between adjacent controls.
      extra = { x: tipLeft - 24, y: tooltipTop - 6, width: tipWidth + 48, height: h + 16 };
    }
    reportShape({
      mode: 'expanded',
      left: leftOf(width),
      spec: { ...fullSpec, width },
      shadow: active && settled && !unionWidth ? 'dock' : null,
      extra,
    });
  });

  function syncTooltipWidth(): void {
    if (!tooltipEl) return;
    const measured = Math.ceil(tooltipEl.getBoundingClientRect().width);
    if (measured > 0 && measured !== tipWidth) {
      tipWidth = measured;
    }
  }

  $effect(() => {
    if (!tipVisible || !tip) return;
    // Re-read whenever tooltip text changes.
    void tip.id;
    void tip.label;
    void tip.sub;
    tick().then(syncTooltipWidth);
  });

  function measure(): void {
    rowWidth = even(rowEl.getBoundingClientRect().width);
    if (appsEl) {
      appsOriginLeft = appsEl.getBoundingClientRect().left;
    }
  }

  // ---- Reveal / collapse ----------------------------------------------------------------------

  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let tooltipTimer: ReturnType<typeof setTimeout> | undefined;
  let hopTimer: ReturnType<typeof setTimeout> | undefined;
  let running: Animation[] = [];

  function resetHover(): void {
    hoveredId = null;
    appsPointerX = null;
    hideTooltip();
  }

  function changeMode(next: DockMode): void {
    if (next === mode) return;
    mode = next;
    settled = false;
    clearTimeout(settleTimer);
    if (next === 'hidden') {
      resetHover();
      // Rust shows the native notch again once the shape is back in it.
      settleTimer = setTimeout(() => mode === 'hidden' && collapsed(), ms('normal') + 20);
      return;
    }
    tick().then(measure);
    settleTimer = setTimeout(() => {
      if (mode === next) settled = true;
    }, ms('normal') + 20);
  }

  // ---- Custom tooltips ------------------------------------------------------------------------

  function showTip(el: HTMLElement | null | undefined, data: Omit<TooltipData, 'anchorX'>): void {
    if (mode !== 'expanded' || !el) return;
    hoveredId = data.id;
    const r = el.getBoundingClientRect();
    const anchorX = r.left + r.width / 2;
    const wasVisible = tipVisible;
    tip = { ...data, anchorX };
    clearTimeout(tooltipTimer);
    if (wasVisible) {
      tipVisible = true;
      return;
    }
    tooltipTimer = setTimeout(() => {
      if (mode === 'expanded' && tip?.id === data.id) {
        tipVisible = true;
      }
    }, TOOLTIP_DELAY_MS);
  }

  function clearTip(id?: string): void {
    if (id && hoveredId !== id) return;
    hoveredId = null;
    hideTooltip();
  }

  function hideTooltip(): void {
    clearTimeout(tooltipTimer);
    tipVisible = false;
    tip = null;
  }

  // ---- Sections & interactions ----------------------------------------------------------------

  let lastSwitch = 0;

  function play(el: Element, frames: Keyframe[], duration: number, easing: string): void {
    running.push(el.animate(frames, { duration, easing }));
  }

  async function switchTo(index: number): Promise<void> {
    const target = view.sections[index];
    if (!target || index === view.active) return;
    lastSwitch = performance.now();
    appsPointerX = null;
    for (const a of running) a.cancel();
    running = [];
    const flipped = Array.from(rowEl.querySelectorAll<HTMLElement>('[data-flip]'));
    const before = flipped.map((el) => el.getBoundingClientRect().left);
    const oldWidth = fullSpec.width;
    view.active = index;
    switchSection(target.id);
    await tick();
    measure();
    const duration = ms('fast');
    if (!duration) return;
    // The surface width follows by its own transition; elements slide to their new place.
    unionWidth = Math.max(oldWidth, fullSpec.width);
    settled = false;
    const easing = motion('easing-bounce') || motion('easing-standard');
    flipped.forEach((el, i) => {
      const dx = before[i] - el.getBoundingClientRect().left;
      if (dx) play(el, [{ transform: `translateX(${dx}px)` }, { transform: 'none' }], duration, easing);
    });
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => {
      unionWidth = 0;
      if (mode === 'expanded') settled = true;
    }, duration + 20);
  }

  function onWheel(e: WheelEvent): void {
    // One section per gesture burst.
    if (performance.now() - lastSwitch < 250 || !e.deltaY) return;
    const next = Math.min(view.sections.length - 1, Math.max(0, view.active + Math.sign(e.deltaY)));
    switchTo(next);
  }

  function appsIn(_node: Element) {
    return {
      duration: ms('fast'),
      css: (t: number) => `opacity: ${Math.min(1, Math.max(0, t))}; transform: translateY(${(1 - t) * 5}px) scale(${0.96 + 0.04 * t})`,
    };
  }

  function onAppsEnter(e: PointerEvent): void {
    if (!appsEl) return;
    appsOriginLeft = appsEl.getBoundingClientRect().left;
    appsPointerX = e.clientX - appsOriginLeft;
  }

  function onAppsMove(e: PointerEvent): void {
    appsPointerX = e.clientX - appsOriginLeft;
  }

  function onAppsLeave(): void {
    appsPointerX = null;
  }

  function clickItem(id: string): void {
    hideTooltip();
    clearTimeout(hopTimer);
    hoppingId = id;
    hopTimer = setTimeout(() => {
      if (hoppingId === id) hoppingId = null;
    }, 430);
    activateItem(id);
  }

  onMount(() => {
    // Registered so the shape's size can transition (unregistered custom properties only flip).
    for (const name of ['--dock-w', '--dock-h', '--dock-s', '--dock-c']) {
      try {
        CSS.registerProperty({ name, syntax: '<length>', inherits: true, initialValue: '0px' });
      } catch {
        // Already registered (hot reload).
      }
    }
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(rowEl);
    const root = document.documentElement;
    const enter = () => reportPointer(true);
    const leave = () => {
      resetHover();
      reportPointer(false);
    };
    root.addEventListener('mouseenter', enter);
    root.addEventListener('mouseleave', leave);
    const unlisten = [
      onDockState((next) => (view = next)),
      onDockMode((change) => changeMode(change.mode)),
      onDockGeometry((next) => (geo = next)),
    ];
    // A mode set before this page listened (e.g. auto-hide off at start-up).
    dockMode().then((m) => m && changeMode(m));
    return () => {
      observer.disconnect();
      root.removeEventListener('mouseenter', enter);
      root.removeEventListener('mouseleave', leave);
      unlisten.forEach((p) => p.then((u) => u()));
    };
  });
</script>

<div class="dock" class:still={!view.animations} class:leaving={mode === 'hidden'}>
  <!-- One surface for every state: notch → expanded. -->
  <div
    class="surface"
    class:on={mode !== 'hidden'}
    style:--dock-w="{surface.width}px"
    style:--dock-h="{surface.height}px"
    style:--dock-s="{surface.shoulder}px"
    style:--dock-c="{surface.corner}px"
    style:--dock-full-h="{geo.height}px"
    role="presentation"
  ></div>

  <!-- Expanded (P10 + L2): left cluster, apps, widgets, actions. -->
  <div class="content full" class:on={mode === 'expanded'} style:left="{leftOf(fullSpec.width) + geo.shoulder}px">
    <div class="row" style:height="{geo.height}px" bind:this={rowEl} onpointerleave={resetHover} role="group" aria-label={t('dock.label')}>
      <div class="left" data-flip onwheel={onWheel} role="group">
        <button
          class="mark hover"
          style:--stagger="0ms"
          onclick={() => {
            hideTooltip();
            openMain();
          }}
          onpointerenter={(e) => showTip(e.currentTarget, { id: 'mark', label: t('dock.mark') })}
          onpointerleave={() => clearTip('mark')}
          onfocus={(e) => showTip(e.currentTarget, { id: 'mark', label: t('dock.mark') })}
          onblur={() => clearTip('mark')}
          aria-label={t('dock.mark')}
        >
          <svg width="12" height="12" viewBox="0 0 14 14" aria-hidden="true">
            <path d="M1 1L13 1L1 13L13 13" />
          </svg>
        </button>
        <div class="dots">
          {#each view.sections as s, i (s.id)}
            {@const dotId = `dot:${s.id}`}
            <button
              class="dot"
              class:active={i === view.active}
              onclick={() => switchTo(i)}
              onpointerenter={(e) =>
                showTip(e.currentTarget, {
                  id: dotId,
                  label: s.name,
                  sub: t('dock.section.position', { index: i + 1, count: view.sections.length }),
                })}
              onpointerleave={() => clearTip(dotId)}
              onfocus={(e) =>
                showTip(e.currentTarget, {
                  id: dotId,
                  label: s.name,
                  sub: t('dock.section.position', { index: i + 1, count: view.sections.length }),
                })}
              onblur={() => clearTip(dotId)}
              aria-label={t('dock.section.switch', { name: s.name })}
              aria-current={i === view.active}
            ></button>
          {/each}
        </div>
      </div>
      <div class="divider" data-flip></div>
      {#key section?.id}
        <div
          class="apps"
          bind:this={appsEl}
          in:appsIn
          onpointerenter={onAppsEnter}
          onpointermove={onAppsMove}
          onpointerleave={onAppsLeave}
          role="group"
        >
          {#each section?.items ?? [] as item, i (item.id)}
            {@const slotId = `item:${item.id}`}
            {@const mag = slotMag(i)}
            <button
              class="slot"
              class:active={item.active}
              class:hovered={hoveredId === slotId}
              class:hopping={hoppingId === item.id}
              style:--stagger="{Math.min(i * 22, 130)}ms"
              style:--mag-scale={mag.scale.toFixed(3)}
              style:--mag-dx="{mag.dx.toFixed(2)}px"
              style:--mag-dy="{mag.dy.toFixed(2)}px"
              style:--mag-glow={mag.glow.toFixed(3)}
              aria-label={item.running ? t('dock.item.running', { name: item.name }) : item.name}
              onclick={() => clickItem(item.id)}
              onpointerenter={(e) =>
                showTip(e.currentTarget, {
                  id: slotId,
                  label: item.name,
                  sub: item.running ? t('dock.item.runningShort') : undefined,
                  live: item.running,
                })}
              onpointerleave={() => clearTip(slotId)}
              onfocus={(e) =>
                showTip(e.currentTarget, {
                  id: slotId,
                  label: item.name,
                  sub: item.running ? t('dock.item.runningShort') : undefined,
                  live: item.running,
                })}
              onblur={() => clearTip(slotId)}
            >
              <span class="slot-icon">
                <AppIcon kind={item.kind} icon={item.icon} size={24} />
              </span>
              <span class="indicator" class:running={item.running} class:active={item.active}></span>
            </button>
          {:else}
            <!-- Icon-only bare plus button when the section is empty (no border or circle). -->
            <button
              class="add hover"
              class:hovered={hoveredId === 'add'}
              style:--stagger="20ms"
              aria-label={t('dock.addApps')}
              onclick={() => {
                hideTooltip();
                openMain();
              }}
              onpointerenter={(e) => showTip(e.currentTarget, { id: 'add', label: t('dock.addApps') })}
              onpointerleave={() => clearTip('add')}
              onfocus={(e) => showTip(e.currentTarget, { id: 'add', label: t('dock.addApps') })}
              onblur={() => clearTip('add')}
            >
              <Glyph name="plus" size={18} on={hoveredId === 'add'} />
            </button>
          {/each}
        </div>
      {/key}
      {#if view.media}
        {@const media = view.media}
        <div class="divider" data-flip></div>
        <div class="media" data-flip style:--stagger="80ms">
          <div
            class="media-info"
            role="presentation"
            onpointerenter={(e) =>
              showTip(e.currentTarget, {
                id: 'media:track',
                label: media.title,
                sub: media.artist || undefined,
              })}
            onpointerleave={() => clearTip('media:track')}
          >
            {#if media.icon}
              <img
                src="{base}{media.icon}-32.png"
                srcset="{base}{media.icon}-32.png 1x, {base}{media.icon}-64.png 2x"
                width="16"
                height="16"
                alt=""
                draggable="false"
              />
            {:else}
              <span class="media-glyph"><Glyph name="music" size={16} /></span>
            {/if}
            <div class="track">
              <span class="title">{media.title}</span>
              {#if media.artist}<span class="artist">{media.artist}</span>{/if}
            </div>
          </div>
          <button
            class="control hover"
            disabled={!media.canPrevious}
            onclick={() => mediaCommand('previous')}
            onpointerenter={(e) => showTip(e.currentTarget, { id: 'media:prev', label: t('dock.media.previous') })}
            onpointerleave={() => clearTip('media:prev')}
            onfocus={(e) => showTip(e.currentTarget, { id: 'media:prev', label: t('dock.media.previous') })}
            onblur={() => clearTip('media:prev')}
            aria-label={t('dock.media.previous')}
          >
            <Glyph name="previous" size={12} on={hoveredId === 'media:prev'} />
          </button>
          <button
            class="control hover"
            onclick={() => mediaCommand('togglePlayPause')}
            onpointerenter={(e) =>
              showTip(e.currentTarget, {
                id: 'media:play',
                label: t(media.playing ? 'dock.media.pause' : 'dock.media.play'),
              })}
            onpointerleave={() => clearTip('media:play')}
            onfocus={(e) =>
              showTip(e.currentTarget, {
                id: 'media:play',
                label: t(media.playing ? 'dock.media.pause' : 'dock.media.play'),
              })}
            onblur={() => clearTip('media:play')}
            aria-label={t(media.playing ? 'dock.media.pause' : 'dock.media.play')}
          >
            <Glyph name={media.playing ? 'pause' : 'playFilled'} size={14} on={hoveredId === 'media:play'} />
          </button>
          <button
            class="control hover"
            disabled={!media.canNext}
            onclick={() => mediaCommand('next')}
            onpointerenter={(e) => showTip(e.currentTarget, { id: 'media:next', label: t('dock.media.next') })}
            onpointerleave={() => clearTip('media:next')}
            onfocus={(e) => showTip(e.currentTarget, { id: 'media:next', label: t('dock.media.next') })}
            onblur={() => clearTip('media:next')}
            aria-label={t('dock.media.next')}
          >
            <Glyph name="next" size={12} on={hoveredId === 'media:next'} />
          </button>
        </div>
      {/if}
      <div class="divider" data-flip></div>
      <div class="actions" data-flip>
        <button
          class="action hover"
          style:--stagger="100ms"
          aria-label={t('dock.action.openZuno')}
          onclick={() => {
            hideTooltip();
            openMain();
          }}
          onpointerenter={(e) => showTip(e.currentTarget, { id: 'action:open', label: t('dock.action.openZuno') })}
          onpointerleave={() => clearTip('action:open')}
          onfocus={(e) => showTip(e.currentTarget, { id: 'action:open', label: t('dock.action.openZuno') })}
          onblur={() => clearTip('action:open')}
        >
          <Glyph name="apps" size={16} on={hoveredId === 'action:open'} />
        </button>
        {#if section?.isSet}
          <button
            class="action hover"
            style:--stagger="120ms"
            aria-label={section.open > 0
              ? t('dock.action.launchSet.running', { name: section.name, open: section.open, total: section.items.length })
              : t('dock.action.launchSet', { name: section.name })}
            onclick={() => {
              hideTooltip();
              launchSet(section.id);
            }}
            onpointerenter={(e) =>
              showTip(e.currentTarget, {
                id: 'action:launch',
                label: t('dock.action.launchSet', { name: section.name }),
                sub:
                  section.open > 0
                    ? t('dock.action.launchSet.count', { open: section.open, total: section.items.length })
                    : undefined,
                live: section.open > 0,
              })}
            onpointerleave={() => clearTip('action:launch')}
            onfocus={(e) =>
              showTip(e.currentTarget, {
                id: 'action:launch',
                label: t('dock.action.launchSet', { name: section.name }),
                sub:
                  section.open > 0
                    ? t('dock.action.launchSet.count', { open: section.open, total: section.items.length })
                    : undefined,
                live: section.open > 0,
              })}
            onblur={() => clearTip('action:launch')}
          >
            <Glyph name="play" size={16} on={section.open > 0 || hoveredId === 'action:launch'} />
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>

{#if tipVisible && tip}
  <div class="tooltip" bind:this={tooltipEl} style:left="{tipLeft}px" style:top="{tooltipTop}px" role="tooltip">
    {#if tip.live}<span class="tip-live"></span>{/if}
    <span class="name">{tip.label}</span>
    {#if tip.sub}<span class="position">{tip.sub}</span>{/if}
  </div>
{/if}

<style>
  /* Only the notch is painted: the rest of the window must stay fully transparent. */
  :global(html),
  :global(body) {
    background: transparent !important;
    overflow: hidden;
  }

  button {
    all: unset;
    box-sizing: border-box;
    position: relative;
    cursor: default;
  }

  /* ---- Surface ---- */
  .dock {
    --d: var(--zuno-motion-duration-normal);
    --e: var(--zuno-motion-easing-bounce);
    --fill: linear-gradient(var(--zuno-color-surface-solid), var(--zuno-color-surface-top));
    --content-delay: 90ms;
  }
  /* Collapse: the shape shrinks back into the notch cleanly without bounce overshoot. */
  .dock.leaving {
    --d: var(--zuno-motion-duration-fast);
    --e: var(--zuno-motion-easing-standard);
  }
  .surface {
    position: absolute;
    top: 0;
    left: calc((100vw - var(--dock-w)) / 2 + var(--dock-s));
    width: calc(var(--dock-w) - 2 * var(--dock-s));
    height: var(--dock-h);
    background: var(--fill) 0 0 / 100% var(--dock-full-h) no-repeat var(--zuno-color-surface-top);
    border-radius: 0 0 var(--dock-c) var(--dock-c);
    opacity: 0;
    transition:
      --dock-w var(--d) var(--e),
      --dock-h var(--d) var(--e),
      --dock-s var(--d) var(--e),
      --dock-c var(--d) var(--e),
      opacity calc(var(--zuno-motion-duration-faster) / 2) linear calc(var(--d) - var(--zuno-motion-duration-faster) / 2);
  }
  .surface.on {
    opacity: 1;
    transition:
      --dock-w var(--d) var(--e),
      --dock-h var(--d) var(--e),
      --dock-s var(--d) var(--e),
      --dock-c var(--d) var(--e),
      opacity 0s;
  }
  /* Shoulders overlap the body by 1 px so no seam shows between them. */
  .surface::before,
  .surface::after {
    content: '';
    position: absolute;
    top: 0;
    width: calc(var(--dock-s) + 1px);
    height: var(--dock-s);
    background: var(--fill) 0 0 / 100% var(--dock-full-h) no-repeat;
  }
  .surface::before {
    left: calc(-1 * var(--dock-s));
    mask: radial-gradient(circle at 0 100%, transparent calc(var(--dock-s) - 0.5px), #000 calc(var(--dock-s) + 0.5px));
  }
  .surface::after {
    right: calc(-1 * var(--dock-s));
    mask: radial-gradient(circle at 100% 100%, transparent calc(var(--dock-s) - 0.5px), #000 calc(var(--dock-s) + 0.5px));
  }

  /* Content fades and pops in once the surface has grown, and leaves first on the way out. */
  .content {
    position: absolute;
    top: 0;
    opacity: 0;
    transform: translateY(-6px);
    pointer-events: none;
    transition:
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-exit),
      transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-exit);
  }
  .content.on {
    opacity: 1;
    transform: none;
    pointer-events: auto;
    transition:
      opacity var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter) var(--content-delay),
      transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-bounce) var(--content-delay);
  }
  .content.on :is(.mark, .slot, .add, .media, .action) {
    animation: dock-item-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-spring)
      calc(var(--content-delay) + var(--stagger, 0ms)) backwards;
  }
  @keyframes dock-item-in {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.84);
    }
  }
  .still .surface,
  .still .content,
  .still .content.on {
    transition: none;
  }
  .still .content.on :is(.mark, .slot, .add, .media, .action) {
    animation: none;
  }

  /* ---- Expanded (taskbar height: 24 px app icons, like the taskbar) ---- */
  .row {
    width: max-content;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .left {
    height: 36px;
    padding-right: 2px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .mark {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    display: grid;
    place-items: center;
    background: linear-gradient(180deg, var(--zuno-color-mark-start), var(--zuno-color-mark-end));
    box-shadow: var(--zuno-shadow-mark);
    transition:
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      filter var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .mark:hover {
    transform: scale(1.14);
    box-shadow:
      0 0 12px var(--zuno-color-accent-glow),
      var(--zuno-shadow-mark);
    filter: brightness(1.08);
  }
  .mark:active {
    transform: scale(0.92);
  }
  .mark path {
    fill: none;
    stroke: var(--zuno-color-mark-glyph);
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .dots {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
  }
  .dot {
    width: 4px;
    height: 4px;
    border-radius: 2px;
    background: var(--zuno-color-section-dot);
    transition:
      height var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-spring),
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .dot:hover {
    transform: scale(1.35);
    background: var(--zuno-color-text-secondary);
  }
  .dot.active {
    height: 10px;
    background: var(--zuno-color-accent);
    box-shadow: var(--zuno-shadow-indicator);
  }
  /* Bigger hit target than the 4 px dot, without changing the layout. */
  .dot::before {
    content: '';
    position: absolute;
    inset: -2px -6px;
  }
  .divider {
    width: 1px;
    height: 20px;
    background: var(--zuno-color-stroke-strong);
  }
  .apps {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  /* ---- App Slots: Fisheye Magnification, Glow & Hop ---- */
  .slot {
    width: 38px;
    height: 40px;
    border-radius: var(--zuno-radius-control);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    padding-top: 2px;
    transition: background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  /* Ambient radial accent glow behind hovered/magnified app icons (no box border). */
  .slot::before,
  .action::before,
  .add::before {
    content: '';
    position: absolute;
    inset: -2px;
    border-radius: 50%;
    background: radial-gradient(circle, var(--zuno-color-accent-glow) 0%, transparent 72%);
    opacity: 0;
    pointer-events: none;
    transition:
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .slot::before {
    opacity: calc(var(--mag-glow, 0) * 0.85);
    transform: scale(calc(0.85 + 0.3 * var(--mag-glow, 0)));
  }
  .slot.active {
    background: var(--zuno-color-subtle-hover);
  }
  .slot-icon {
    position: relative;
    display: grid;
    place-items: center;
    transform-origin: center top;
    transform: translate3d(var(--mag-dx, 0px), var(--mag-dy, 0px), 0) scale(var(--mag-scale, 1));
    transition:
      transform 110ms var(--zuno-motion-easing-enter),
      filter var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
    will-change: transform;
  }
  .slot.hovered .slot-icon {
    filter: drop-shadow(0 3px 8px var(--zuno-color-accent-glow)) brightness(1.07) saturate(1.18);
  }
  .slot:active .slot-icon {
    transform: translate3d(var(--mag-dx, 0px), calc(var(--mag-dy, 0px) + 1px), 0) scale(0.92);
  }
  .slot.hopping .slot-icon {
    animation: dock-hop 420ms var(--zuno-motion-easing-spring);
  }
  @keyframes dock-hop {
    0% {
      transform: translate3d(var(--mag-dx, 0px), var(--mag-dy, 0px), 0) scale(var(--mag-scale, 1));
    }
    25% {
      transform: translate3d(var(--mag-dx, 0px), calc(var(--mag-dy, 0px) - 1px), 0) scale(1.14, 0.88);
    }
    60% {
      transform: translate3d(var(--mag-dx, 0px), calc(var(--mag-dy, 0px) + 4px), 0) scale(1.24);
    }
    100% {
      transform: translate3d(var(--mag-dx, 0px), var(--mag-dy, 0px), 0) scale(var(--mag-scale, 1));
    }
  }
  .indicator {
    position: relative;
    width: 6px;
    height: 3px;
    border-radius: 2px;
    transition:
      width var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring),
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      box-shadow var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .indicator.running {
    background: var(--zuno-color-text-tertiary);
  }
  .indicator.active {
    width: 14px;
    background: var(--zuno-color-accent);
    box-shadow: var(--zuno-shadow-indicator);
  }

  /* ---- Icon-only borderless Add button ---- */
  .add {
    width: 34px;
    height: 34px;
    display: grid;
    place-items: center;
    border-radius: var(--zuno-radius-control);
    color: var(--zuno-color-glyph);
    transition: transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .add :global(.glyph) {
    position: relative;
    color: var(--zuno-color-glyph);
    transition: transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .add:hover {
    transform: translateY(1px);
  }
  .add:hover :global(.glyph) {
    transform: scale(1.22);
  }
  .add:hover::before {
    opacity: 0.75;
    transform: scale(1.1);
  }
  .add:active {
    transform: scale(0.9);
  }

  /* ---- Media module ---- */
  .media {
    box-sizing: border-box;
    height: 34px;
    padding: 0 9px 0 8px;
    display: flex;
    align-items: center;
    gap: 7px;
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      var(--zuno-shadow-card);
  }
  .media-info {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .media img,
  .media-glyph {
    flex: none;
    display: block;
  }
  .media-glyph {
    color: var(--zuno-color-text-secondary);
  }
  .track {
    display: flex;
    flex-direction: column;
    max-width: 120px;
    line-height: 13px;
    white-space: nowrap;
  }
  .track span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .title {
    font-size: 11px;
    font-weight: var(--zuno-font-weight-semibold);
  }
  .artist {
    font-size: 10px;
    color: var(--zuno-color-text-secondary);
  }
  .control {
    width: 22px;
    height: 22px;
    border-radius: var(--zuno-radius-control);
    display: grid;
    place-items: center;
    color: var(--zuno-color-glyph);
    transition:
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .control:hover:not(:disabled) {
    transform: scale(1.18);
  }
  .control:active:not(:disabled) {
    transform: scale(0.9);
  }
  .control:disabled {
    opacity: 0.35;
  }

  /* ---- Actions (borderless icon buttons with glow & spring scale) ---- */
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .action {
    width: 32px;
    height: 32px;
    border-radius: var(--zuno-radius-control);
    display: grid;
    place-items: center;
    color: var(--zuno-color-glyph);
    transition: transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .action :global(.glyph) {
    position: relative;
    transition: transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .action:hover {
    transform: translateY(1px);
  }
  .action:hover :global(.glyph) {
    transform: scale(1.2);
  }
  .action:hover::before {
    opacity: 0.75;
    transform: scale(1.1);
  }
  .action:active {
    transform: scale(0.9);
  }

  /* Hover and press fade a subtle overlay (opacity only). */
  .hover::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--zuno-color-subtle-hover);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .hover:hover::after {
    opacity: 1;
  }
  .hover:active::after {
    background: var(--zuno-color-subtle-pressed);
  }
  .mark.hover::after {
    background: var(--zuno-color-mark-glyph);
  }
  .mark.hover:hover::after {
    opacity: 0.14;
  }

  /* ---- Custom Unified Dock Tooltip ---- */
  .tooltip {
    position: absolute;
    box-sizing: border-box;
    height: 28px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    white-space: nowrap;
    pointer-events: none;
    background: linear-gradient(var(--zuno-color-surface-top), var(--zuno-color-popup));
    border-radius: var(--zuno-radius-control);
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-window-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 4px 12px var(--zuno-color-shadow-tooltip);
    transition: left var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
    animation: tooltip-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  .tip-live {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--zuno-color-accent);
    box-shadow: 0 0 6px var(--zuno-color-accent-glow);
  }
  .tooltip .name {
    font-weight: var(--zuno-font-weight-semibold);
  }
  .tooltip .position {
    color: var(--zuno-color-text-tertiary);
  }
  @keyframes tooltip-in {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.92);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tooltip,
    .slot.hopping .slot-icon,
    .content.on :is(.mark, .slot, .add, .media, .action) {
      animation: none;
    }
    .tooltip,
    .slot-icon {
      transition: none;
    }
  }
</style>
