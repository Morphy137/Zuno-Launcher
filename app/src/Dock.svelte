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
  import { appIconSources } from './lib/icon-scheme.svelte';
  import { PointerGate } from './lib/pointer-gate.svelte';
  import { artUrl } from './components/widgets/media';
  import { renewalLabel } from './components/widgets/subscriptions';
  import { pressBounce } from './lib/motion';

  interface TooltipData {
    id: string;
    label: string;
    sub?: string;
    anchorX: number;
  }

  /** Shape constants; the body height follows the real taskbar and can change at run time. */
  let geo = $state(bootData().dock!);
  const tooltipTop = $derived(geo.height + 10);
  const TOOLTIP_DELAY_MS = 100;
  const TOOLTIP_MARGIN = 12;

  let view = $state<DockView>(initialView() ?? { sections: [], active: 0, media: null, renewal: null, runningSet: null, animations: true });
  let mode = $state<DockMode>('hidden');
  /** Shape is at rest: the native shadow may show under it. */
  let settled = $state(false);
  /** Measured content row width, CSS px. */
  let rowMeasured = $state(0);
  /** Old width kept clickable while a narrower section animates in. */
  let unionWidth = $state(0);

  /** Active hover / focus state (zero cost when pointer is away). */
  let hoveredId = $state<string | null>(null);

  /** Unified custom dock tooltip state. */
  let tip = $state<TooltipData | null>(null);
  let tipVisible = $state(false);
  let tipWidth = $state(120);

  let rowEl: HTMLDivElement;
  let dockEl: HTMLDivElement;
  /** No hover, tooltips or clicks while the dock grows or shrinks. */
  const gate = new PointerGate();
  let tooltipEl = $state<HTMLDivElement>();

  const section = $derived(view.sections[view.active] ?? view.sections[0]);
  /** Page viewport; the interface size (page zoom) changes it at run time. */
  let viewport = $state({ width: window.innerWidth, dpr: window.devicePixelRatio });
  /** The row width rounded up to an even number of device pixels, so the centred shape sits on
   * whole pixels at any interface size (a zoom change keeps the CSS width but changes the ratio). */
  const rowWidth = $derived((Math.ceil((rowMeasured * viewport.dpr) / 2) * 2) / viewport.dpr);
  // Shoulders and corners land on device pixels: the clip path antialiases at the exact geometry,
  // so a fractional edge would draw a half-covered column along the dock's straight sides.
  const fullSpec = $derived<NotchSpec>({
    width: rowWidth + 2 * snap(geo.shoulder, viewport.dpr),
    height: geo.height,
    shoulder: snap(geo.shoulder, viewport.dpr),
    corner: snap(geo.corner, viewport.dpr),
  });
  /** What the surface is shaped like now; CSS transitions morph between the notch and the dock. */
  const surface = $derived(mode === 'expanded' ? fullSpec : geo.notch);
  /** Left edge of the content row: inside the left shoulder of the expanded shape. */
  const contentLeft = $derived(leftOf(fullSpec.width) + fullSpec.shoulder);

  const tipLeft = $derived.by(() => {
    if (!tip) return 0;
    const maxLeft = Math.max(TOOLTIP_MARGIN, viewport.width - tipWidth - TOOLTIP_MARGIN);
    return Math.round(Math.min(maxLeft, Math.max(TOOLTIP_MARGIN, tip.anchorX - tipWidth / 2)));
  });

  /** Centred left edge of a shape `width` wide (widths are even, so it lands on a whole pixel). */
  function leftOf(width: number): number {
    const { width: page, dpr } = viewport;
    return Math.round(((page - width) / 2) * dpr) / dpr;
  }

  /** `v` CSS px rounded to whole device pixels. */
  function snap(v: number, dpr: number): number {
    return Math.round(v * dpr) / dpr;
  }

  const motion = (name: string) =>
    getComputedStyle(document.documentElement).getPropertyValue(`--zuno-motion-${name}`).trim();
  const ms = (name: string) => (view.animations ? parseFloat(motion(`duration-${name}`)) : 0);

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
    // Untransformed border-box width (content + padding), not getBoundingClientRect: the content
    // is still scaled (0.96) while it pops in, which made the dock too narrow and cut its right end.
    const style = getComputedStyle(rowEl);
    rowMeasured =
      (parseFloat(style.width) || 0) + (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0);
  }

  // ---- Reveal / collapse ----------------------------------------------------------------------

  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let tooltipTimer: ReturnType<typeof setTimeout> | undefined;
  let running: Animation[] = [];

  function resetHover(): void {
    hoveredId = null;
    hideTooltip();
  }

  function changeMode(next: DockMode): void {
    if (next === mode) return;
    mode = next;
    settled = false;
    clearTimeout(settleTimer);
    if (next === 'hidden') {
      gate.close();
      resetHover();
      // Rust shows the native notch again once the shape is back in it: the content leaves first
      // (faster), then the body retracts (fast).
      settleTimer = setTimeout(() => mode === 'hidden' && collapsed(), ms('faster') + ms('fast') + 20);
      return;
    }
    tick().then(measure);
    gate.settle(dockEl);
    settleTimer = setTimeout(() => {
      if (mode === next) settled = true;
    }, ms('normal') + 20);
  }

  // ---- Custom tooltips ------------------------------------------------------------------------

  function showTip(el: HTMLElement | null | undefined, data: Omit<TooltipData, 'anchorX'>): void {
    if (mode !== 'expanded' || gate.blocked || !el) return;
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

  function clickItem(id: string, slot: HTMLElement): void {
    hideTooltip();
    if (view.animations) pressBounce(slot.querySelector('.slot-icon'));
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
    // A new interface size zooms the page: re-centre and re-report the shape.
    const onResize = () => (viewport = { width: window.innerWidth, dpr: window.devicePixelRatio });
    window.addEventListener('resize', onResize);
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
      window.removeEventListener('resize', onResize);
      root.removeEventListener('mouseenter', enter);
      root.removeEventListener('mouseleave', leave);
      unlisten.forEach((p) => p.then((u) => u()));
    };
  });
</script>

<svelte:window onpointermove={gate.move} />

<!-- The shape's size lives on the root so the surface and the content's clip morph together. -->
<div
  class="dock"
  class:still={!view.animations}
  class:leaving={mode === 'hidden'}
  class:blocked={gate.blocked}
  style:--dock-w="{surface.width}px"
  style:--dock-h="{surface.height}px"
  style:--dock-s="{surface.shoulder}px"
  style:--dock-c="{surface.corner}px"
  style:--dock-full-h="{geo.height}px"
  style:--content-left="{contentLeft}px"
  bind:this={dockEl}
>
  <!-- One surface for every state: notch → expanded. -->
  <div class="surface" class:on={mode !== 'hidden'} role="presentation"></div>

  <!-- Expanded (P10 + L2): Open Zuno and section dots, apps, media. -->
  <div class="content full" class:on={mode === 'expanded'} style:left="{contentLeft}px">
    <div class="row" style:height="{geo.height}px" bind:this={rowEl} onpointerleave={resetHover} role="group" aria-label={t('dock.label')}>
      <div class="left" data-flip onwheel={onWheel} role="group">
        <button
          class="open hover"
          style:--stagger="0ms"
          onclick={() => {
            hideTooltip();
            openMain();
          }}
          onpointerenter={(e) => showTip(e.currentTarget, { id: 'open', label: t('dock.openZuno') })}
          onpointerleave={() => clearTip('open')}
          onfocus={(e) => showTip(e.currentTarget, { id: 'open', label: t('dock.openZuno') })}
          onblur={() => clearTip('open')}
          aria-label={t('dock.openZuno')}
        >
          <Glyph name="apps" size={20} on={hoveredId === 'open'} />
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
        <div class="apps" in:appsIn role="group">
          {#each section?.items ?? [] as item, i (item.id)}
            {@const slotId = `item:${item.id}`}
            <button
              class="slot"
              class:active={item.active}
              class:hovered={hoveredId === slotId}
              style:--stagger="{Math.min(i * 22, 130)}ms"
              aria-label={item.running ? t('dock.item.running', { name: item.name }) : item.name}
              onclick={(e) => clickItem(item.id, e.currentTarget)}
              onpointerenter={(e) =>
                showTip(e.currentTarget, {
                  id: slotId,
                  label: item.name,
                })}
              onpointerleave={() => clearTip(slotId)}
              onfocus={(e) =>
                showTip(e.currentTarget, {
                  id: slotId,
                  label: item.name,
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
              <Glyph name="plus" size={24} on={hoveredId === 'add'} />
            </button>
          {/each}
        </div>
      {/key}
      {#if view.renewal || view.runningSet || view.media}
        <div class="divider" data-flip></div>
      {/if}
      {#if view.renewal}
        {@const renewal = view.renewal}
        <div
          class="well renewal"
          data-flip
          style:--stagger="60ms"
          role="presentation"
          onpointerenter={(e) =>
            showTip(e.currentTarget, { id: 'renewal', label: renewal.name, sub: renewalLabel(renewal.days) })}
          onpointerleave={() => clearTip('renewal')}
        >
          <span class="ring">
            <svg width="26" height="26" viewBox="0 0 26 26" aria-hidden="true">
              <circle class="track-ring" cx="13" cy="13" r="11" pathLength="100" />
              <circle class="progress" cx="13" cy="13" r="11" pathLength="100" stroke-dasharray="{renewal.progress * 100} 100" />
            </svg>
            {#if renewal.icon}
              <AppIcon kind="app" icon={renewal.icon} size={14} />
            {:else}
              <span class="initial" aria-hidden="true">{renewal.name.slice(0, 1).toUpperCase()}</span>
            {/if}
          </span>
          <span class="text">
            <span class="title">{renewal.name}</span>
            <span class="artist" class:soon={renewal.days <= 3}>{renewalLabel(renewal.days)}</span>
          </span>
        </div>
      {/if}
      {#if view.runningSet}
        {@const running = view.runningSet}
        {@const detail = t('widgets.running.detail', { open: running.open, total: running.total })}
        <div
          class="well running"
          data-flip
          style:--stagger="70ms"
          role="presentation"
          onpointerenter={(e) => showTip(e.currentTarget, { id: 'running', label: running.name, sub: detail })}
          onpointerleave={() => clearTip('running')}
        >
          <span class="set-folder" aria-hidden="true">
            {#each running.items as glyph}
              <AppIcon kind={glyph.kind} icon={glyph.icon} size={9} />
            {/each}
          </span>
          <span class="text">
            <span class="title">{running.name}</span>
            <span class="artist"><span class="live"></span>{detail}</span>
          </span>
        </div>
      {/if}
      {#if view.media}
        {@const media = view.media}
        <div class="well media" data-flip style:--stagger="80ms">
          {#if media.art}
            <span class="glow" style:background-image="url({artUrl(media.art)})" aria-hidden="true"></span>
          {/if}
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
            {#if media.art}
              <span class="art">
                <img src={artUrl(media.art)} width="26" height="26" alt="" draggable="false" />
                {#if media.icon}
                  <img class="badge" {...appIconSources(media.icon)} width="12" height="12" alt="" draggable="false" />
                {/if}
              </span>
            {:else if media.icon}
              <img
                {...appIconSources(media.icon)}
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
    </div>
  </div>
</div>

{#if tipVisible && tip}
  <div class="tooltip" bind:this={tooltipEl} style:left="{tipLeft}px" style:top="{tooltipTop}px" role="tooltip">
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
    /* When the shape starts to morph: at once on reveal, after the content has left on collapse. */
    --shape-delay: 0ms;
    /* Scales with the Motion setting (0 when it is off). */
    --content-delay: calc(var(--zuno-motion-duration-normal) * 0.4);
    transition:
      --dock-w var(--d) var(--e) var(--shape-delay),
      --dock-h var(--d) var(--e) var(--shape-delay),
      --dock-s var(--d) var(--e) var(--shape-delay),
      --dock-c var(--d) var(--e) var(--shape-delay);
  }
  /* Collapse in two beats: the content fades and settles inside the dock, then the body retracts
     into the notch (accelerating, no overshoot). */
  .dock.leaving {
    --d: var(--zuno-motion-duration-fast);
    --e: var(--zuno-motion-easing-exit);
    --shape-delay: var(--zuno-motion-duration-faster);
  }
  /* One shape, one fill: shoulders, body and corners are a single clip path over one gradient
     (solid at the screen edge, surface top at the full height), so there is no seam and no
     colour step where the shoulders meet the body. The gradient keeps the full dock height while
     the shape grows, so colours never shift during the reveal. */
  .surface {
    position: absolute;
    top: 0;
    left: calc((100vw - var(--dock-w)) / 2);
    width: var(--dock-w);
    height: var(--dock-h);
    background: linear-gradient(to bottom, var(--zuno-color-surface-solid), var(--zuno-color-surface-top)) 0 0 /
      100% var(--dock-full-h) no-repeat var(--zuno-color-surface-top);
    clip-path: shape(
      from 0 0,
      hline to 100%,
      arc to calc(100% - var(--dock-s)) var(--dock-s) of var(--dock-s),
      vline to calc(100% - var(--dock-c)),
      arc to calc(100% - var(--dock-s) - var(--dock-c)) 100% of var(--dock-c) cw,
      hline to calc(var(--dock-s) + var(--dock-c)),
      arc to var(--dock-s) calc(100% - var(--dock-c)) of var(--dock-c) cw,
      vline to var(--dock-s),
      arc to 0 0 of var(--dock-s),
      close
    );
    opacity: 0;
    transition: opacity calc(var(--zuno-motion-duration-faster) / 2) linear
      calc(var(--shape-delay) + var(--d) - var(--zuno-motion-duration-faster) / 2);
  }
  .surface.on {
    opacity: 1;
    transition: opacity 0s;
  }
  /* Depth, both inside the surface's own clip (an inset box-shadow would not follow it): a soft
     sheen on the lower half, and a 1 px rim light along the whole outline. The rim is the shape
     minus the same shape inset by 1 px (even-odd), with every arc offset by 1 px. */
  .surface::before,
  .surface::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  .surface::before {
    background: linear-gradient(to bottom, transparent, transparent 40%, var(--zuno-color-sheen)) 0 0 / 100%
      var(--dock-full-h) no-repeat;
  }
  .surface::after {
    background: var(--zuno-color-highlight);
    clip-path: shape(
      evenodd from 0 0,
      hline to 100%,
      arc to calc(100% - var(--dock-s)) var(--dock-s) of var(--dock-s),
      vline to calc(100% - var(--dock-c)),
      arc to calc(100% - var(--dock-s) - var(--dock-c)) 100% of var(--dock-c) cw,
      hline to calc(var(--dock-s) + var(--dock-c)),
      arc to var(--dock-s) calc(100% - var(--dock-c)) of var(--dock-c) cw,
      vline to var(--dock-s),
      arc to 0 0 of var(--dock-s),
      close,
      move to 0 -1px,
      hline to 100%,
      arc to calc(100% - var(--dock-s) - 1px) var(--dock-s) of calc(var(--dock-s) + 1px),
      vline to calc(100% - var(--dock-c)),
      arc to calc(100% - var(--dock-s) - var(--dock-c)) calc(100% - 1px) of max(0px, calc(var(--dock-c) - 1px)) cw,
      hline to calc(var(--dock-s) + var(--dock-c)),
      arc to calc(var(--dock-s) + 1px) calc(100% - var(--dock-c)) of max(0px, calc(var(--dock-c) - 1px)) cw,
      vline to var(--dock-s),
      arc to 0 -1px of calc(var(--dock-s) + 1px),
      close
    );
  }
  /* Content fades and pops in while the surface grows, and leaves first on the way out. It is
     clipped to the shape's body as it is at every frame (between the shoulders, above the bottom
     corners), so no icon is ever drawn outside the dock. */
  .content {
    position: absolute;
    top: 0;
    opacity: 0;
    transform: scale(0.96);
    transform-origin: 50% 0;
    pointer-events: none;
    clip-path: inset(
      0 max(0px, calc(var(--content-left) + 100% - (100vw + var(--dock-w)) / 2 + var(--dock-s)))
        max(0px, calc(100% - var(--dock-h)))
        max(0px, calc((100vw - var(--dock-w)) / 2 + var(--dock-s) - var(--content-left))) round 0 0 var(--dock-c)
        var(--dock-c)
    );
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
  .dock.blocked .content.on {
    pointer-events: none;
  }
  .content.on :is(.open, .slot, .add, .well) {
    animation: dock-item-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-spring)
      calc(var(--content-delay) + var(--stagger, 0ms)) backwards;
  }
  @keyframes dock-item-in {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.84);
    }
  }
  .still,
  .still .surface,
  .still .content,
  .still .content.on {
    transition: none;
  }
  .still .content.on :is(.open, .slot, .add, .well) {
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
  /* Opens the main window: a borderless glyph like the app slots, with the same glow. */
  .open {
    width: 32px;
    height: 32px;
    border-radius: var(--zuno-radius-control);
    display: grid;
    place-items: center;
    color: var(--zuno-color-glyph);
    transition: transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .open :global(.glyph) {
    position: relative;
    transition: scale var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .open:hover :global(.glyph) {
    scale: 1.12;
  }
  .open:hover::before {
    opacity: 0.32;
    transform: scale(1.08);
  }
  .open:active {
    transform: scale(0.9);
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
  /* Engraved: a dark rim with a light edge beside it. */
  .divider {
    width: 2px;
    height: 20px;
    background: linear-gradient(to right, var(--zuno-color-stroke-strong) 1px, var(--zuno-color-highlight) 1px);
  }
  .apps {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  /* ---- App slots: smooth hover expand and glow; a click plays one press (`pressBounce`) ---- */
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
  /* Ambient radial accent glow behind hovered icons (no box border). */
  .slot::before,
  .open::before,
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
      transform var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .slot:hover::before,
  .slot:focus-visible::before {
    opacity: 0.36;
    transform: scale(1.1);
  }
  .slot.active {
    background: var(--zuno-color-subtle-hover);
  }
  .slot-icon {
    position: relative;
    display: grid;
    place-items: center;
    transform-origin: center center;
    filter: drop-shadow(0 1px 1px var(--zuno-color-shadow-menu)) drop-shadow(0 4px 6px var(--zuno-color-shadow));
    transition:
      scale var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter),
      filter var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .slot:hover .slot-icon,
  .slot:focus-visible .slot-icon,
  .slot.hovered .slot-icon {
    scale: 1.12;
    filter: drop-shadow(0 1px 1px var(--zuno-color-shadow-menu)) drop-shadow(0 6px 8px var(--zuno-color-shadow))
      brightness(1.04) saturate(1.06);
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

  /* ---- Icon-only borderless Add button (matches slot footprint so empty sets never shrink) ---- */
  .add {
    width: 38px;
    height: 40px;
    display: grid;
    place-items: center;
    border-radius: var(--zuno-radius-control);
    color: var(--zuno-color-glyph);
  }
  .add :global(.glyph) {
    position: relative;
    color: var(--zuno-color-glyph);
    transition: scale var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .add:hover :global(.glyph) {
    scale: 1.12;
  }
  .add:hover::before {
    opacity: 0.32;
    transform: scale(1.08);
  }
  .add:active {
    transform: scale(0.9);
  }

  /* ---- Wells: carved into the slab (media, next renewal, running set) ---- */
  .well {
    box-sizing: border-box;
    position: relative;
    overflow: hidden;
    height: 34px;
    padding: 0 9px 0 8px;
    display: flex;
    align-items: center;
    gap: 7px;
    background: var(--zuno-color-well);
    border-radius: 8px;
  }
  /* Above the artwork glow: soft shadow along the top, a light lip along the bottom. */
  .well::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      inset 0 2px 4px var(--zuno-color-well-shadow),
      inset 0 -1px 0 var(--zuno-color-highlight);
    pointer-events: none;
  }
  .well > :not(.glow) {
    position: relative;
  }
  /* A pool of the artwork's colour behind the artwork only (not a wash over the whole well),
     blurred once per track change; the well clips it. */
  .glow {
    position: absolute;
    left: -14px;
    top: -16px;
    width: 84px;
    height: 66px;
    border-radius: 50%;
    background-size: cover;
    background-position: center;
    filter: blur(18px) saturate(1.4);
    opacity: var(--zuno-color-well-glow);
  }
  .media {
    padding-left: 4px;
    padding-right: 6px;
  }
  .art {
    position: relative;
    flex: none;
    width: 26px;
    height: 26px;
  }
  .art > img:first-child {
    display: block;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    object-fit: cover;
    box-shadow:
      0 2px 5px var(--zuno-color-well-shadow),
      inset 0 1px 0 var(--zuno-color-highlight);
  }
  .art > .badge {
    position: absolute;
    right: -3px;
    bottom: -3px;
    filter: drop-shadow(0 1px 1px var(--zuno-color-well-shadow));
  }
  .text {
    display: flex;
    flex-direction: column;
    max-width: 120px;
    line-height: 13px;
    white-space: nowrap;
  }
  .text span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ring {
    position: relative;
    flex: none;
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
  }
  .ring svg {
    position: absolute;
    inset: 0;
    transform: rotate(-90deg);
  }
  .ring circle {
    fill: none;
    stroke-width: 2.5;
  }
  .track-ring {
    stroke: var(--zuno-color-track);
  }
  .progress {
    stroke: var(--zuno-color-accent);
    stroke-linecap: round;
  }
  .initial {
    font-size: 10px;
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-secondary);
  }
  .artist.soon {
    color: var(--zuno-color-accent-glyph);
    font-weight: var(--zuno-font-weight-semibold);
  }
  .set-folder {
    flex: none;
    width: 22px;
    height: 22px;
    padding: 3px;
    box-sizing: border-box;
    display: grid;
    grid-template-columns: 1fr 1fr;
    place-items: center;
    gap: 2px;
    border-radius: 6px;
    background: linear-gradient(var(--zuno-color-card-top), var(--zuno-color-card-bottom));
    box-shadow: inset 0 0 0 1px var(--zuno-color-card-stroke);
  }
  .live {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 4px;
    border-radius: 3px;
    vertical-align: 1px;
    background: var(--zuno-color-success);
    box-shadow: var(--zuno-shadow-success);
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

  /* ---- Dock labels: floating text under the hovered control, no box ---- */
  /* The label sits over whatever is under the dock (wallpaper, windows), so a tight halo in the
     theme's own surface color keeps it readable on light and dark backgrounds alike. */
  .tooltip {
    position: absolute;
    box-sizing: border-box;
    height: 28px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    white-space: nowrap;
    pointer-events: none;
    color: var(--zuno-color-text-primary);
    text-shadow:
      0 0 1px var(--zuno-color-surface-solid),
      0 0 1px var(--zuno-color-surface-solid),
      0 0 2px var(--zuno-color-surface-solid),
      0 0 3px var(--zuno-color-surface-solid),
      0 0 7px var(--zuno-color-surface-solid);
    transition: left var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
    animation: tooltip-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .tooltip .name {
    font-weight: var(--zuno-font-weight-semibold);
  }
  .tooltip .position {
    color: var(--zuno-color-text-secondary);
  }
  @keyframes tooltip-in {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
  :global(:root[data-motion='off']) .tooltip,
  :global(:root[data-motion='off']) .content.on :is(.open, .slot, .add, .well) {
    animation: none;
  }
  :global(:root[data-motion='off']) .tooltip,
  :global(:root[data-motion='off']) .slot-icon,
  :global(:root[data-motion='off']) .add :global(.glyph),
  :global(:root[data-motion='off']) .open :global(.glyph) {
    transition: none;
  }
</style>
