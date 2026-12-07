<script lang="ts">
  import { onMount, tick } from 'svelte';
  import AppIcon from './components/AppIcon.svelte';
  import DockIcon from './components/DockIcon.svelte';
  import { bootData } from './lib/boot';
  import {
    activateItem,
    collapsed,
    dockMode,
    expand,
    initialView,
    launchSet,
    mediaCommand,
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
  const TOOLTIP_DELAY_MS = 400;

  let view = $state<DockView>(initialView() ?? { sections: [], active: 0, media: null, animations: true });
  let mode = $state<DockMode>('hidden');
  /** Shape is at rest: the native shadow may show under it. */
  let settled = $state(false);
  let tooltip = $state(false);
  let rowWidth = $state(0);
  let pillWidth = $state(0);
  /** Old width kept clickable while a narrower section animates in. */
  let unionWidth = $state(0);

  let rowEl: HTMLDivElement;
  let pillEl: HTMLDivElement;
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
  /** What the surface is shaped like now; CSS transitions morph between these. */
  const surface = $derived(mode === 'expanded' ? fullSpec : mode === 'peek' ? peekSpec : geo.notch);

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

  // ---- Shape reports: Rust clips hit-testing to them and paints the shadow ---------------------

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
    rowWidth = even(rowEl.getBoundingClientRect().width);
    pillWidth = even(pillEl.getBoundingClientRect().width);
  }

  // ---- Reveal / collapse ----------------------------------------------------------------------
  // The surface morphs between the notch, the peek and the expanded shape with CSS transitions on
  // its size, so a reveal grows out of the notch, peek → expanded morphs, a collapse shrinks back
  // and an interruption reverses from wherever the shape is.

  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let tooltipTimer: ReturnType<typeof setTimeout> | undefined;
  let running: Animation[] = [];

  function changeMode(next: DockMode): void {
    if (next === mode) return;
    mode = next;
    settled = false;
    clearTimeout(settleTimer);
    if (next === 'hidden') {
      hideTooltip();
      // Rust shows the native notch again once the shape is back in it.
      settleTimer = setTimeout(() => mode === 'hidden' && collapsed(), ms('normal') + 20);
      return;
    }
    settleTimer = setTimeout(() => {
      if (mode === next) settled = true;
    }, ms('normal') + 20);
  }

  // ---- Sections -------------------------------------------------------------------------------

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
    const easing = motion('easing-standard');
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
    observer.observe(pillEl);
    const root = document.documentElement;
    const enter = () => reportPointer(true);
    const leave = () => {
      hideTooltip();
      reportPointer(false);
    };
    root.addEventListener('mouseenter', enter);
    root.addEventListener('mouseleave', leave);
    const unlisten = [onDockState((next) => (view = next)), onDockMode((change) => changeMode(change.mode))];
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
  <!-- One surface for every state: notch → peek → expanded. -->
  <div
    class="surface"
    class:on={mode !== 'hidden'}
    style:--dock-w="{surface.width}px"
    style:--dock-h="{surface.height}px"
    style:--dock-s="{surface.shoulder}px"
    style:--dock-c="{surface.corner}px"
    onclick={() => mode === 'peek' && expand()}
    role="presentation"
  ></div>

  <!-- Peek (R2): active section and its running apps. -->
  <div
    class="content peek"
    class:on={mode === 'peek'}
    style:left="{leftOf(peekSpec.width) + geo.shoulder}px"
    style:height="{peekSpec.height}px"
    role="button"
    tabindex="-1"
    aria-label={t('dock.label')}
    onclick={() => expand()}
    onkeydown={() => {}}
  >
    <div class="pill" bind:this={pillEl}>
      <span class="status" class:live={runningApps.length > 0}></span>
      <span class="name">{section?.name ?? ''}</span>
      <span class="count">{t('dock.peek.running', { count: runningApps.length })}</span>
      {#each runningApps.slice(0, PEEK_ICONS) as app (app.id)}
        <AppIcon kind={app.kind} icon={app.icon} size={14} />
      {/each}
    </div>
  </div>

  <!-- Expanded (P10 + L2): left cluster, apps, widgets, actions. -->
  <div class="content full" class:on={mode === 'expanded'} style:left="{leftOf(fullSpec.width) + geo.shoulder}px">
    <div class="row" bind:this={rowEl}>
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
            <!-- An empty section still shows the whole dock, with a way to fill it. -->
            <button class="add hover" onclick={() => openMain()}>
              <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1v10M1 6h10" /></svg>
              {t('dock.addApps')}
            </button>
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

  /* ---- Surface ----
     Body with rounded bottom corners plus two concave shoulders drawn as radial gradients: both
     are analytically anti-aliased (an SVG path only gets a few coverage levels), and the window
     region (hit-testing only) sits 2 px outside, so no edge is ever cut. */
  .dock {
    --d: var(--zuno-motion-duration-normal);
    --e: var(--zuno-motion-easing-enter);
  }
  /* Collapse: the shape shrinks back into the notch first and only fades in its last frames. */
  .dock.leaving {
    --d: var(--zuno-motion-duration-normal);
    --e: var(--zuno-motion-easing-standard);
  }
  .surface {
    position: absolute;
    top: 0;
    left: calc((100vw - var(--dock-w)) / 2 + var(--dock-s));
    width: calc(var(--dock-w) - 2 * var(--dock-s));
    height: var(--dock-h);
    background: var(--zuno-color-surface-solid);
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
  }
  .surface::before {
    left: calc(-1 * var(--dock-s));
    background: radial-gradient(
      circle at 0 100%,
      transparent calc(var(--dock-s) - 0.5px),
      var(--zuno-color-surface-solid) calc(var(--dock-s) + 0.5px)
    );
  }
  .surface::after {
    right: calc(-1 * var(--dock-s));
    background: radial-gradient(
      circle at 100% 100%,
      transparent calc(var(--dock-s) - 0.5px),
      var(--zuno-color-surface-solid) calc(var(--dock-s) + 0.5px)
    );
  }

  /* Content fades and settles in once the surface has grown, and leaves first on the way out. */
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
      transform var(--zuno-motion-duration-normal) var(--zuno-motion-easing-enter) var(--content-delay);
  }
  .dock {
    --content-delay: 70ms;
  }
  .still .surface,
  .still .content,
  .still .content.on {
    transition: none;
  }

  /* ---- Peek ---- */
  .pill {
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
    transition:
      height var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard),
      background-color var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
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
    transition: transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .slot:hover {
    transform: translateY(-1px);
  }
  .slot:active,
  .action:active,
  .add:active,
  .mark:active {
    transform: scale(0.94);
  }
  .slot.active {
    background: var(--zuno-color-card);
  }
  .indicator {
    width: 6px;
    height: 3px;
    border-radius: 2px;
    transition: width var(--zuno-motion-duration-fast) var(--zuno-motion-easing-standard);
  }
  .indicator.running {
    background: var(--zuno-color-text-tertiary);
  }
  .indicator.active {
    width: 14px;
    background: var(--zuno-color-accent);
  }
  .add {
    height: 32px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    border-radius: var(--zuno-radius-control);
    font-size: 12px;
    color: var(--zuno-color-text-secondary);
    white-space: nowrap;
    box-shadow: inset 0 0 0 1px var(--zuno-color-stroke-strong);
    transition: transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .add path {
    stroke: currentColor;
    stroke-width: 1.4;
    stroke-linecap: round;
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
    transition: transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .mark {
    transition: transform var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }

  /* Hover and press fade an overlay (opacity only). */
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
    animation: tooltip-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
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
      transform: translateY(-4px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tooltip {
      animation: none;
    }
  }
</style>
