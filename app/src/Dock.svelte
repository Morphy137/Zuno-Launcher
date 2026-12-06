<script lang="ts">
  import { onMount, tick } from 'svelte';
  import AppIcon from './components/AppIcon.svelte';
  import DockIcon from './components/DockIcon.svelte';
  import { bootData } from './lib/boot';
  import {
    activateItem,
    collapsed,
    expand,
    initialView,
    launchSet,
    mediaCommand,
    notchPath,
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

  const geo = bootData().dock!;
  const base = 'http://zuno-icon.localhost/';
  /** Running apps shown in the peek pill. */
  const PEEK_ICONS = 4;
  /** v6 L2: tooltip 8 px under the body, 10 px right of the mark. */
  const TOOLTIP_TOP = geo.height + 8;
  const TOOLTIP_INSET = 10;
  const DWELL_MS = 300;
  const TOOLTIP_DELAY_MS = 400;

  let view = $state<DockView>(initialView() ?? { sections: [], active: 0, media: null, animations: true });
  let mode = $state<DockMode>('hidden');
  /** Layers on screen; both during the peek → expanded morph. */
  let showPeek = $state(false);
  let showFull = $state(false);
  /** Shape is at rest: the native shadow may show under it. */
  let settled = $state(false);
  let tooltip = $state(false);
  let winWidth = $state(window.innerWidth);
  let rowWidth = $state(0);
  let pillWidth = $state(0);
  /** Old width kept clickable while a narrower section animates in. */
  let unionWidth = $state(0);
  let pointerInside = false;

  let rowEl: HTMLDivElement;
  let pillEl: HTMLDivElement;
  let fullEl: HTMLDivElement;
  let peekEl: HTMLDivElement;
  let fullShapeEl: SVGSVGElement;
  let tooltipEl = $state<HTMLDivElement>();

  const section = $derived(view.sections[view.active] ?? view.sections[0]);
  const runningApps = $derived(section?.items.filter((i) => i.running) ?? []);
  const fullSpec = $derived<NotchSpec>({
    width: rowWidth + 2 * geo.shoulder,
    height: geo.height,
    shoulder: geo.shoulder,
    corner: geo.corner,
  });
  const peekSpec = $derived<NotchSpec>({
    width: pillWidth + 2 * geo.shoulder,
    height: geo.peekHeight,
    shoulder: geo.shoulder,
    corner: geo.corner,
  });

  /** Centred left edge on a whole device pixel, so the Rust region lines up exactly. */
  function leftOf(width: number): number {
    const dpr = window.devicePixelRatio;
    return Math.round(((winWidth - width) / 2) * dpr) / dpr;
  }

  const motion = (name: string) =>
    getComputedStyle(document.documentElement).getPropertyValue(`--zuno-motion-${name}`).trim();
  const ms = (name: string) => (view.animations ? parseFloat(motion(`duration-${name}`)) : 0);

  // ---- Shape reports: Rust clips the window to them and paints the shadow --------------------

  $effect(() => {
    if (!rowWidth) return;
    const width = Math.max(fullSpec.width, unionWidth);
    const active = mode === 'expanded';
    let extra = null;
    if (active && tooltip && tooltipEl) {
      const r = tooltipEl.getBoundingClientRect();
      // Room for the tooltip shadow (0 2 6).
      extra = { x: r.x - 6, y: r.y - 6, width: r.width + 12, height: r.height + 14 };
    }
    reportShape({
      mode: 'expanded',
      left: leftOf(width),
      spec: { ...fullSpec, width },
      shadow: active && settled && !unionWidth ? 'dock' : null,
      extra,
    });
  });

  $effect(() => {
    if (!pillWidth) return;
    reportShape({
      mode: 'peek',
      left: leftOf(peekSpec.width),
      spec: peekSpec,
      shadow: mode === 'peek' && settled ? 'peek' : null,
      extra: null,
    });
  });

  function measure(): void {
    rowWidth = Math.ceil(rowEl.getBoundingClientRect().width);
    pillWidth = Math.ceil(pillEl.getBoundingClientRect().width);
  }

  // ---- Reveal / collapse ----------------------------------------------------------------------

  let running: Animation[] = [];
  let dwell: ReturnType<typeof setTimeout> | undefined;
  let tooltipTimer: ReturnType<typeof setTimeout> | undefined;

  function stopAnimations(): void {
    for (const a of running) a.cancel();
    running = [];
  }

  function play(el: Element, frames: Keyframe[], duration: number, easing: string): Animation {
    const a = el.animate(frames, { duration, easing, fill: 'both' });
    running.push(a);
    return a;
  }

  const slideIn = [{ transform: 'translateY(-100%)' }, { transform: 'none' }];
  const slideOut = [{ transform: 'none' }, { transform: 'translateY(-100%)' }];

  async function changeMode(next: DockMode, byHotkey: boolean, inside: boolean): Promise<void> {
    const previous = mode;
    if (next === previous) return;
    mode = next;
    settled = false;
    cancelDwell();
    stopAnimations();
    if (next === 'hidden') {
      tooltip = false;
      const layer = showFull ? fullEl : peekEl;
      const done = async () => {
        if (mode !== 'hidden') return;
        stopAnimations();
        showFull = showPeek = false;
        // The DOM must be hidden before Rust suspends the page, or a reveal would flash it.
        await tick();
        if (mode === 'hidden') collapsed();
      };
      if (!ms('fast')) return done();
      play(layer, slideOut, ms('fast'), motion('easing-exit')).finished.then(done, () => {});
      return;
    }
    const settle = () => {
      if (mode === next) settled = true;
    };
    if (next === 'peek') {
      showFull = false;
      showPeek = true;
      await tick();
      if (inside && !byHotkey) startDwell();
      if (!ms('normal')) return settle();
      play(peekEl, slideIn, ms('normal'), motion('easing-enter')).finished.then(settle, () => {});
      return;
    }
    // Expanded.
    const morph = previous === 'peek' && showPeek && ms('normal') > 0;
    showFull = true;
    await tick();
    if (!ms('normal')) {
      showPeek = false;
      return settle();
    }
    if (morph) {
      // Container transform: the full dock grows out of the pill while the pill fades into it.
      const sx = peekSpec.width / fullSpec.width;
      const sy = peekSpec.height / fullSpec.height;
      play(peekEl, [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: `scale(${1 / sx}, ${1 / sy})` }], ms('faster'), motion('easing-standard'));
      play(fullEl, [{ opacity: 0, transform: `scale(${sx}, ${sy})` }, { opacity: 1, transform: 'none' }], ms('normal'), motion('easing-enter'))
        .finished.then(() => {
          showPeek = false;
          settle();
        }, () => {});
    } else {
      showPeek = false;
      play(fullEl, slideIn, ms('normal'), motion('easing-enter')).finished.then(settle, () => {});
    }
  }

  function cancelDwell(): void {
    clearTimeout(dwell);
    dwell = undefined;
  }

  function startDwell(): void {
    cancelDwell();
    dwell = setTimeout(() => {
      if (mode === 'peek') expand();
    }, DWELL_MS);
  }

  // ---- Sections -------------------------------------------------------------------------------

  let lastSwitch = 0;

  async function switchTo(index: number): Promise<void> {
    const target = view.sections[index];
    if (!target || index === view.active) return;
    lastSwitch = performance.now();
    const flipped = Array.from(rowEl.querySelectorAll<HTMLElement>('[data-flip]'));
    const before = flipped.map((el) => el.getBoundingClientRect().left);
    const oldWidth = fullSpec.width;
    view.active = index;
    switchSection(target.id);
    await tick();
    measure();
    const duration = ms('fast');
    if (!duration) return;
    const easing = motion('easing-standard');
    unionWidth = Math.max(oldWidth, fullSpec.width);
    settled = false;
    play(fullShapeEl, [{ transform: `scaleX(${oldWidth / fullSpec.width})` }, { transform: 'none' }], duration, easing);
    flipped.forEach((el, i) => {
      const dx = before[i] - el.getBoundingClientRect().left;
      if (dx) play(el, [{ transform: `translateX(${dx}px)` }, { transform: 'none' }], duration, easing);
    });
    setTimeout(() => {
      unionWidth = 0;
      if (mode === 'expanded') settled = true;
    }, duration);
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
      css: (t: number) => `opacity: ${t}; transform: translateY(${(1 - t) * 4}px)`,
    };
  }

  function showTooltipSoon(): void {
    clearTimeout(tooltipTimer);
    tooltipTimer = setTimeout(() => (tooltip = mode === 'expanded'), TOOLTIP_DELAY_MS);
  }

  function hideTooltip(): void {
    clearTimeout(tooltipTimer);
    tooltip = false;
  }

  /** Row padding before the mark (v6 L2). */
  const ROW_PADDING = 12;
  const tooltipLeft = $derived(leftOf(fullSpec.width) + geo.shoulder + ROW_PADDING + TOOLTIP_INSET);

  onMount(() => {
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(rowEl);
    observer.observe(pillEl);
    const onResize = () => (winWidth = window.innerWidth);
    window.addEventListener('resize', onResize);
    const root = document.documentElement;
    const enter = () => {
      pointerInside = true;
      reportPointer(true);
    };
    const leave = () => {
      pointerInside = false;
      cancelDwell();
      hideTooltip();
      reportPointer(false);
    };
    root.addEventListener('mouseenter', enter);
    root.addEventListener('mouseleave', leave);
    const unlisten = [
      onDockState((next) => (view = next)),
      onDockMode((change) => changeMode(change.mode, change.byHotkey, change.pointerInside || pointerInside)),
    ];
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', onResize);
      root.removeEventListener('mouseenter', enter);
      root.removeEventListener('mouseleave', leave);
      unlisten.forEach((p) => p.then((u) => u()));
    };
  });
</script>

<!-- Peek (R2): active section and its running apps. -->
<div
  class="layer peek"
  class:on={showPeek}
  bind:this={peekEl}
  style:left="{leftOf(peekSpec.width)}px"
  style:width="{peekSpec.width}px"
  style:height="{peekSpec.height}px"
  role="button"
  tabindex="-1"
  aria-label={t('dock.label')}
  onclick={() => expand()}
  onkeydown={() => {}}
  onpointermove={() => mode === 'peek' && !dwell && startDwell()}
>
  <svg class="shape" width={peekSpec.width} height={peekSpec.height} aria-hidden="true">
    <path d={notchPath(peekSpec)} />
  </svg>
  <div class="pill" bind:this={pillEl} style:left="{geo.shoulder}px">
    <span class="status" class:live={runningApps.length > 0}></span>
    <span class="name">{section?.name ?? ''}</span>
    <span class="count">{t('dock.peek.running', { count: runningApps.length })}</span>
    {#each runningApps.slice(0, PEEK_ICONS) as app (app.id)}
      <AppIcon kind={app.kind} icon={app.icon} size={14} />
    {/each}
  </div>
</div>

<!-- Expanded (P10 + L2): left cluster, apps, widgets, actions. -->
<div
  class="layer full"
  class:on={showFull}
  bind:this={fullEl}
  style:left="{leftOf(fullSpec.width)}px"
  style:width="{fullSpec.width}px"
  style:height="{fullSpec.height}px"
>
  <svg class="shape" bind:this={fullShapeEl} width={fullSpec.width} height={fullSpec.height} aria-hidden="true">
    <path d={notchPath(fullSpec)} />
  </svg>
  <div class="row" bind:this={rowEl} style:left="{geo.shoulder}px">
    <div
      class="left"
      data-flip
      onwheel={onWheel}
      onpointerenter={showTooltipSoon}
      onpointerleave={hideTooltip}
      role="group"
    >
      <button class="mark hover" onclick={() => openMain()} aria-label={t('dock.mark')}>
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
          <path d="M1 1L13 1L1 13L13 13" />
        </svg>
      </button>
      <div class="dots">
        {#each view.sections as s, i (s.id)}
          <button
            class="dot"
            class:active={i === view.active}
            onclick={() => switchTo(i)}
            aria-label={t('dock.section.switch', { name: s.name })}
            aria-current={i === view.active}
          ></button>
        {/each}
      </div>
    </div>
    <div class="divider" data-flip></div>
    {#key section?.id}
      <div class="apps" in:appsIn>
        {#each section?.items ?? [] as item (item.id)}
          <button
            class="slot hover"
            class:active={item.active}
            title={item.running ? t('dock.item.running', { name: item.name }) : item.name}
            onclick={() => activateItem(item.id)}
          >
            <AppIcon kind={item.kind} icon={item.icon} size={26} />
            <span class="indicator" class:running={item.running} class:active={item.active}></span>
          </button>
        {:else}
          <span class="empty">{t('dock.empty')}</span>
        {/each}
      </div>
    {/key}
    {#if view.media}
      {@const media = view.media}
      <div class="divider" data-flip></div>
      <div class="media" data-flip>
        {#if media.icon}
          <img
            src="{base}{media.icon}-32.png"
            srcset="{base}{media.icon}-32.png 1x, {base}{media.icon}-64.png 2x"
            width="18"
            height="18"
            alt=""
            draggable="false"
          />
        {:else}
          <span class="media-glyph"><DockIcon name="music" size={18} /></span>
        {/if}
        <div class="track">
          <span class="title">{media.title}</span>
          {#if media.artist}<span class="artist">{media.artist}</span>{/if}
        </div>
        <button
          class="control"
          disabled={!media.canPrevious}
          onclick={() => mediaCommand('previous')}
          aria-label={t('dock.media.previous')}
        >
          <DockIcon name="previous" size={12} />
        </button>
        <button
          class="control"
          onclick={() => mediaCommand('togglePlayPause')}
          aria-label={t(media.playing ? 'dock.media.pause' : 'dock.media.play')}
        >
          <DockIcon name={media.playing ? 'pause' : 'playFilled'} size={14} />
        </button>
        <button
          class="control"
          disabled={!media.canNext}
          onclick={() => mediaCommand('next')}
          aria-label={t('dock.media.next')}
        >
          <DockIcon name="next" size={12} />
        </button>
      </div>
    {/if}
    <div class="divider" data-flip></div>
    <div class="actions" data-flip>
      <button class="action hover" onclick={() => openMain()} title={t('dock.action.openZuno')}>
        <DockIcon name="open" size={16} />
      </button>
      {#if section?.isSet}
        <button
          class="action hover"
          onclick={() => launchSet(section.id)}
          title={section.open > 0
            ? t('dock.action.launchSet.running', { name: section.name, open: section.open, total: section.items.length })
            : t('dock.action.launchSet', { name: section.name })}
        >
          <DockIcon name="play" size={16} />
        </button>
      {/if}
    </div>
  </div>
</div>

{#if tooltip && section}
  <div class="tooltip" bind:this={tooltipEl} style:left="{tooltipLeft}px" style:top="{TOOLTIP_TOP}px" role="tooltip">
    <span class="name">{section.name}</span>
    <span class="position">
      {t('dock.section.position', { index: view.active + 1, count: view.sections.length })}
    </span>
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

  .layer {
    position: absolute;
    top: 0;
    visibility: hidden;
    pointer-events: none;
    transform-origin: 50% 0;
    will-change: transform, opacity;
  }
  .layer.on {
    visibility: visible;
    pointer-events: auto;
  }
  .shape {
    position: absolute;
    inset: 0;
    display: block;
    overflow: visible;
    transform-origin: 50% 0;
  }
  .shape path {
    fill: var(--zuno-color-surface-solid);
  }

  /* ---- Peek ---- */
  .pill {
    position: absolute;
    top: 0;
    height: 34px;
    width: max-content;
    /* v6 R2 centres this content in a 180 px frame: 11.5 px each side. */
    padding: 0 11.5px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    white-space: nowrap;
  }
  .status {
    width: 6px;
    height: 6px;
    border-radius: 3px;
    background: var(--zuno-color-text-tertiary);
  }
  .status.live {
    background: var(--zuno-color-success);
  }
  .pill .name {
    font-weight: var(--zuno-font-weight-semibold);
  }
  .count {
    color: var(--zuno-color-text-secondary);
  }

  /* ---- Expanded ---- */
  .row {
    position: absolute;
    top: 0;
    height: 64px;
    width: max-content;
    padding: 0 12px;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .left {
    height: 40px;
    padding-right: 2px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .mark {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: linear-gradient(180deg, var(--zuno-color-mark-start), var(--zuno-color-mark-end));
  }
  .mark path {
    fill: none;
    stroke: var(--zuno-color-text-on-accent);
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
  }
  .dot.active {
    height: 10px;
    background: var(--zuno-color-accent);
  }
  /* Bigger hit target than the 4 px dot, without changing the layout. */
  .dot::before {
    content: '';
    position: absolute;
    inset: -2px -6px;
  }
  .divider {
    width: 1px;
    height: 26px;
    background: var(--zuno-color-stroke-strong);
  }
  .apps {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .slot {
    width: 40px;
    height: 46px;
    border-radius: var(--zuno-radius-control);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .slot.active {
    background: var(--zuno-color-card);
  }
  .indicator {
    width: 6px;
    height: 3px;
    border-radius: 2px;
  }
  .indicator.running {
    background: var(--zuno-color-text-tertiary);
  }
  .indicator.active {
    width: 14px;
    background: var(--zuno-color-accent);
  }
  .empty {
    padding: 0 8px;
    font-size: 12px;
    color: var(--zuno-color-text-secondary);
    white-space: nowrap;
  }
  .media {
    box-sizing: border-box;
    height: 40px;
    padding: 0 9px;
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--zuno-color-card);
    border: 1px solid var(--zuno-color-stroke);
    border-radius: var(--zuno-radius-control);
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
    max-width: 128px;
    line-height: 1.33;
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
    color: var(--zuno-color-text-primary);
    transition: opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .control::before {
    content: '';
    position: absolute;
    inset: -6px -3px;
  }
  .control:hover {
    opacity: 0.7;
  }
  .control:disabled {
    opacity: 0.35;
  }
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
    color: var(--zuno-color-text-primary);
  }

  /* Hover and press fade an overlay (opacity only, 100 ms). */
  .hover::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--zuno-color-subtle-hover);
    opacity: 0;
    transition: opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .hover:hover::after {
    opacity: 1;
  }
  .hover:active::after {
    background: var(--zuno-color-subtle-pressed);
  }
  .mark.hover::after {
    background: var(--zuno-color-text-on-accent);
  }
  .mark.hover:hover::after {
    opacity: 0.12;
  }

  .tooltip {
    position: absolute;
    box-sizing: border-box;
    height: 26px;
    padding: 0 7px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    white-space: nowrap;
    background: var(--zuno-color-popup);
    border: 1px solid var(--zuno-color-stroke);
    border-radius: var(--zuno-radius-control);
    box-shadow: 0 2px 6px var(--zuno-color-shadow-tooltip);
    animation: fade-in var(--zuno-motion-duration-faster) var(--zuno-motion-easing-enter);
  }
  .tooltip .name {
    font-weight: var(--zuno-font-weight-semibold);
  }
  .tooltip .position {
    color: var(--zuno-color-text-tertiary);
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tooltip {
      animation: none;
    }
  }
</style>
