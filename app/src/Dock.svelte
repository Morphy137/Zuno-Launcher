<script lang="ts">
  import { onMount, tick } from 'svelte';
  import AppIcon from './components/AppIcon.svelte';
  import Glyph from './components/Glyph.svelte';
  import { bootData } from './lib/boot';
  import {
    activateItem,
    closeWindows,
    collapsed,
    dockMode,
    focusWindow,
    initialView,
    itemWindows,
    mediaCommand,
    newWindow,
    onDockGeometry,
    onDockMode,
    onDockState,
    openMain,
    reportPointer,
    reportShape,
    showPreviews,
    switchSection,
    type DockItem,
    type DockMode,
    type DockView,
    type DockWindow,
    type NotchSpec,
  } from './lib/dock';
  import { t } from './lib/i18n.svelte';
  import { appIconSources } from './lib/icon-scheme.svelte';
  import { PointerGate } from './lib/pointer-gate.svelte';
  import { artUrl } from './components/widgets/media';
  import { renewalLabel } from './components/widgets/subscriptions';
  import { duration, easing, pop, pressBounce } from './lib/motion';

  interface TooltipData {
    id: string;
    label: string;
    sub?: string;
    anchorX: number;
    /** An app slot: its label is the name only, and it may open the rich card. */
    item?: boolean;
  }

  /** Rich hover card (v12 T5) of one app. */
  interface CardData {
    item: DockItem;
    /** The set the app belongs to (the active section, when it is a set). */
    set: string | null;
    windows: DockWindow[];
    anchorX: number;
  }

  /** Shape constants; the body height follows the real taskbar and can change at run time. */
  let geo = $state(bootData().dock!);
  const tooltipTop = $derived(geo.height + 10);
  const TOOLTIP_DELAY_MS = 100;
  const TOOLTIP_MARGIN = 12;
  /** Concave fillet where the drip label meets the dock body (v12 T1). */
  const DRIP_FILLET = 10;
  /** Resting this long on an app opens the rich card. */
  const CARD_DELAY_MS = 900;
  /** Time to travel between a slot and the card (and to cross gaps between inline slots). */
  const LEAVE_GRACE_MS = 250;
  /** A label outlives its control this long, so moving to the next one glides it instead of
   * hiding and showing it again. */
  const TIP_GRACE_MS = 140;
  const CARD_PREVIEWS = 3;
  const CARD_GAP = 8;

  let view = $state<DockView>(
    initialView() ?? {
      sections: [],
      active: 0,
      media: null,
      renewal: null,
      runningSet: null,
      animations: true,
      tooltip: 'drip',
      richCard: false,
    },
  );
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

  let card = $state<CardData | null>(null);
  let cardEl = $state<HTMLDivElement>();
  let cardWidth = $state(296);
  let cardHeight = $state(180);
  let cardTimer: ReturnType<typeof setTimeout> | undefined;
  let graceTimer: ReturnType<typeof setTimeout> | undefined;
  let previewTimer: ReturnType<typeof setTimeout> | undefined;
  let previewsShown = false;

  const tipStyle = $derived(view.tooltip ?? 'drip');
  /** T4: app names live inside the dock under their icon. */
  const inline = $derived(tipStyle === 'inline');
  /** The tooltip drawn under the dock (inline app labels are drawn in their slot). */
  const floating = $derived(tipVisible && !!tip && !card && !(inline && tip.item));
  const floatingKind = $derived(tipStyle === 'drip' ? 'drip' : 'capsule');
  /** Index of the app whose inline label shows; its neighbours make room. */
  const inlineIndex = $derived.by(() => {
    if (!inline || !tipVisible || !tip?.item || card) return -1;
    return (section?.items ?? []).findIndex((i) => `item:${i.id}` === tip!.id);
  });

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

  /** The label as last shown: it keeps its text while it retracts after the pointer left. */
  let shownTip = $state<TooltipData | null>(null);
  $effect(() => {
    if (floating && tip) shownTip = tip;
    else if (!view.animations) shownTip = null;
  });
  const floatingTip = $derived(tip ?? shownTip);

  const tipLeft = $derived.by(() => {
    // A retracting label stays where it was.
    const tip = floatingTip;
    if (!tip) return 0;
    if (floatingKind === 'drip') {
      // The drip hangs from the straight bottom edge of the body, never from its corners.
      const left = leftOf(fullSpec.width) + fullSpec.shoulder + fullSpec.corner;
      const right = leftOf(fullSpec.width) + fullSpec.width - fullSpec.shoulder - fullSpec.corner;
      const ideal = tip.anchorX - tipWidth / 2;
      if (right - left < tipWidth) return Math.round(ideal);
      return Math.round(Math.min(right - tipWidth, Math.max(left, ideal)));
    }
    const maxLeft = Math.max(TOOLTIP_MARGIN, viewport.width - tipWidth - TOOLTIP_MARGIN);
    return Math.round(Math.min(maxLeft, Math.max(TOOLTIP_MARGIN, tip.anchorX - tipWidth / 2)));
  });
  /** The drip continues the body (overlapping its 1 px rim); the capsule floats under it. */
  const tipTop = $derived(floatingKind === 'drip' ? geo.height - 1 : tooltipTop);

  const cardLeft = $derived.by(() => {
    if (!card) return 0;
    const maxLeft = Math.max(TOOLTIP_MARGIN, viewport.width - cardWidth - TOOLTIP_MARGIN);
    return Math.round(Math.min(maxLeft, Math.max(TOOLTIP_MARGIN, card.anchorX - cardWidth / 2)));
  });
  const cardTop = $derived(geo.height + CARD_GAP);

  /** How far an app slot slides aside for the inline label of the slot `rel` places away. */
  function push(rel: number): number {
    const step = Math.abs(rel) === 1 ? 10 : Math.abs(rel) === 2 ? 4 : 0;
    return Math.sign(rel) * step;
  }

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
    if (active && card) {
      // From the body down, so the pointer can travel from the slot into the card.
      extra = { x: cardLeft - 24, y: geo.height - 2, width: cardWidth + 48, height: CARD_GAP + cardHeight + 30 };
    } else if (active && floatingTip && (floating || shownTip)) {
      // Kept until the exit animation ends (`shownTip` clears then): the window region clips
      // drawing, so dropping it first would cut the retracting label away at once.
      const h = tooltipEl?.getBoundingClientRect().height || 28;
      // Generous room for tooltip shadow and smooth horizontal glide between adjacent controls.
      extra = { x: tipLeft - 24, y: tipTop - 6, width: tipWidth + 48, height: tipTop - geo.height + h + 22 };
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
    if (!card || !cardEl) return;
    void card.windows.length;
    tick().then(() => {
      if (!cardEl) return;
      cardWidth = Math.ceil(cardEl.offsetWidth);
      cardHeight = Math.ceil(cardEl.offsetHeight);
    });
  });


  /** Hiding retracts the label upward: the drip slides back under the body (its frame clips it at
   * the body's lower edge, no fade), the capsule lifts and fades. */
  function tipOut(_node: Element) {
    const drip = floatingKind === 'drip';
    return {
      duration: duration('fast'),
      easing: easing('exit'),
      css: (t: number) =>
        drip
          ? `transform: translateY(${-(1 - t) * 100}%)`
          : `opacity: ${t}; transform: translateY(${(1 - t) * -6}px) scale(${0.9 + 0.1 * t})`,
    };
  }

  /** Side padding of the floating label: the drip also holds its two fillets. */
  const tipPadding = $derived(floatingKind === 'drip' ? DRIP_FILLET + 12 : 14);

  function syncTooltipWidth(): void {
    const text = tooltipEl?.querySelector<HTMLElement>('.tip-text');
    if (!text) return;
    // The text's layout width (the enter animation scales the tooltip); the body gets an explicit
    // width so it can ease to the next label's width while it glides.
    const measured = Math.ceil(text.offsetWidth) + 2 * tipPadding;
    const body = text.parentElement!;
    if (!body.dataset.sized) {
      // A label that just appeared takes its width at once; only a gliding one eases.
      body.dataset.sized = '1';
      body.style.transition = 'none';
      requestAnimationFrame(() => requestAnimationFrame(() => (body.style.transition = '')));
    }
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
    void tipPadding;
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
    if (card && mode === 'expanded') {
      // The pointer may be on its way into the card.
      startGrace();
      return;
    }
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
      closeCard();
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

  function showTip(el: HTMLElement | null | undefined, data: Omit<TooltipData, 'anchorX'>, item?: DockItem): void {
    if (mode !== 'expanded' || gate.blocked || !el) return;
    clearTimeout(graceTimer);
    hoveredId = data.id;
    const r = el.getBoundingClientRect();
    const anchorX = r.left + r.width / 2;
    const wasVisible = tipVisible;
    tip = { ...data, anchorX };
    clearTimeout(tooltipTimer);
    clearTimeout(cardTimer);
    if (view.richCard && item) {
      // An open card follows the pointer to the next app at once; otherwise it waits for a rest.
      if (card) openCard(item, anchorX);
      else cardTimer = setTimeout(() => openCard(item, anchorX), CARD_DELAY_MS);
    } else if (card) {
      closeCard();
    }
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
    clearTimeout(cardTimer);
    if (!id) {
      hoveredId = null;
      hideTooltip();
      return;
    }
    // The pointer may only be crossing the gap to the next control: keep the label so it glides.
    startGrace(card || (inline && id.startsWith('item:')) ? LEAVE_GRACE_MS : TIP_GRACE_MS);
  }

  function hideTooltip(): void {
    clearTimeout(tooltipTimer);
    clearTimeout(cardTimer);
    clearTimeout(graceTimer);
    tipVisible = false;
    tip = null;
    closeCard();
  }

  function startGrace(delay = LEAVE_GRACE_MS): void {
    clearTimeout(graceTimer);
    graceTimer = setTimeout(() => {
      hoveredId = null;
      hideTooltip();
    }, delay);
  }

  // ---- Rich hover card (v12 T5) ---------------------------------------------------------------

  async function openCard(item: DockItem, anchorX: number): Promise<void> {
    if (mode !== 'expanded') return;
    const windows = item.running ? await itemWindows(item.id).catch(() => []) : [];
    if (mode !== 'expanded' || hoveredId !== `item:${item.id}`) return;
    const swapping = card !== null;
    hidePreviews();
    card = { item, set: section?.isSet ? section.name : null, windows, anchorX };
    // Previews appear once the card has grown (DWM draws them at once, unanimated).
    clearTimeout(previewTimer);
    previewTimer = setTimeout(placePreviews, (swapping ? ms('faster') : ms('normal')) + 20);
  }

  function placePreviews(): void {
    if (!card || !cardEl) return;
    const slots = Array.from(cardEl.querySelectorAll<HTMLElement>('[data-hwnd]')).map((el) => {
      const r = el.getBoundingClientRect();
      return { hwnd: Number(el.dataset.hwnd), rect: { x: r.left, y: r.top, width: r.width, height: r.height } };
    });
    if (!slots.length) return;
    previewsShown = true;
    showPreviews(slots);
  }

  function hidePreviews(): void {
    clearTimeout(previewTimer);
    if (previewsShown) {
      previewsShown = false;
      showPreviews([]);
    }
  }

  function closeCard(): void {
    clearTimeout(cardTimer);
    hidePreviews();
    card = null;
  }

  function cardAction(run: () => Promise<void>): void {
    hoveredId = null;
    hideTooltip();
    run().catch(() => {});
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
    closeCard();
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
        <div class="apps" class:inline in:appsIn role="group">
          {#each section?.items ?? [] as item, i (item.id)}
            {@const slotId = `item:${item.id}`}
            {@const rel = inlineIndex < 0 ? 0 : i - inlineIndex}
            <button
              class="slot"
              class:active={item.active}
              class:hovered={hoveredId === slotId}
              class:labelled={inlineIndex >= 0 && rel === 0}
              class:near={inlineIndex >= 0 && Math.abs(rel) === 1}
              style:--stagger="{Math.min(i * 22, 130)}ms"
              style:--push="{inlineIndex < 0 ? 0 : push(rel)}px"
              aria-label={item.running ? t('dock.item.running', { name: item.name }) : item.name}
              onclick={(e) => clickItem(item.id, e.currentTarget)}
              onpointerenter={(e) => showTip(e.currentTarget, { id: slotId, label: item.name, item: true }, item)}
              onpointerleave={() => clearTip(slotId)}
              onfocus={(e) => showTip(e.currentTarget, { id: slotId, label: item.name, item: true }, item)}
              onblur={() => clearTip(slotId)}
            >
              <span class="slot-icon">
                <AppIcon kind={item.kind} icon={item.icon} size={24} />
              </span>
              <span class="indicator" class:running={item.running} class:active={item.active}></span>
              {#if inline}<span class="inline-label" aria-hidden="true">{item.name}</span>{/if}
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

{#if floating && shownTip}
  <!-- T1 drip (slides out from under the body, clipped at its lower edge) or T3 capsule; apps
       show their name only. -->
  <div class="tip-frame {floatingKind}-frame" style:left="{tipLeft}px" style:top="{tipTop}px">
    <div
      class="tooltip {floatingKind}"
      bind:this={tooltipEl}
      style:--fillet="{DRIP_FILLET}px"
      role="tooltip"
      out:tipOut
      onoutroend={() => (shownTip = null)}
    >
      <span class="tip-body" style:width="{tipWidth}px">
        <span class="tip-text">
          <span class="name">{shownTip.label}</span>
          {#if shownTip.sub && !shownTip.item}<span class="position">{shownTip.sub}</span>{/if}
        </span>
      </span>
    </div>
  </div>
{/if}

{#if card}
  {@const item = card.item}
  {@const count = card.windows.length}
  <div
    class="card"
    bind:this={cardEl}
    style:left="{cardLeft}px"
    style:top="{cardTop}px"
    role="dialog"
    aria-label={item.name}
    tabindex="-1"
    onpointerenter={() => clearTimeout(graceTimer)}
    onpointerleave={() => startGrace()}
    out:pop={{ size: 'faster', ease: 'exit', start: 0.96 }}
  >
    <div class="card-head">
      <AppIcon kind={item.kind} icon={item.icon} size={24} />
      <span class="text">
        <span class="card-name">{item.name}</span>
        <span class="artist">
          {#if count}<span class="live"></span>{/if}{count
            ? t(count === 1 ? 'dock.card.windows.one' : 'dock.card.windows.other', { count })
            : t('dock.card.notRunning')}{card.set ? ` · ${card.set}` : ''}
        </span>
      </span>
    </div>
    {#if count}
      <div class="previews">
        {#each card.windows.slice(0, CARD_PREVIEWS) as w (w.hwnd)}
          <button class="preview" onclick={() => cardAction(() => focusWindow(w.hwnd))} aria-label={w.title}>
            <span class="thumb" data-hwnd={w.hwnd}></span>
            <span class="caption">{w.title}</span>
          </button>
        {/each}
      </div>
      {#if count > CARD_PREVIEWS}
        <span class="more">{t('dock.card.more', { count: count - CARD_PREVIEWS })}</span>
      {/if}
    {/if}
    <div class="card-actions">
      <button class="action hover" onclick={() => cardAction(() => newWindow(item.id))}>
        <Glyph name="plus" size={14} />{t(count ? 'dock.card.newWindow' : 'dock.card.open')}
      </button>
      {#if count}
        <button class="action hover" onclick={() => cardAction(() => closeWindows(item.id))}>
          <Glyph name="close" size={14} />{t('dock.card.closeAll')}
        </button>
      {/if}
    </div>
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

  /* ---- Dock labels (v12): drip (T1), capsule (T3), inline (T4) and the rich card (T5) ---- */
  .tip-frame {
    position: absolute;
    pointer-events: none;
    transition: left var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  /* The drip lives under the body: anything above the joint is cut, so it slides out from beneath
     the dock and back under it (room is left for its shadow on the other sides). */
  .drip-frame {
    clip-path: inset(0 -40px -40px -40px);
  }
  .tooltip {
    box-sizing: border-box;
    height: 30px;
    white-space: nowrap;
    font-size: 12px;
    color: var(--zuno-color-text-primary);
    transform-origin: 50% 0;
  }
  .tip-body {
    box-sizing: border-box;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    transition: width var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .tip-text {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .tooltip .name {
    font-weight: var(--zuno-font-weight-semibold);
  }
  .tooltip .position {
    color: var(--zuno-color-text-secondary);
  }
  /* T1: the slab itself flows down from the control: the colour of the body's lower edge (surface
     top, where its gradient ends), the same 1 px rim, concave fillets like the dock shoulders. The
     shadow sits on a wrapper (a clip path would cut it) and starts below the joint. It slides out
     from under the body and back under it on hide (`drip-in`, `tipOut`). */
  .drip {
    /* Offset by more than its blur: no shadow reaches above the joint, so the body keeps its own
       colour right up to the drip. */
    filter: drop-shadow(0 12px 9px var(--zuno-color-shadow));
    animation: drip-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
  }
  .drip .tip-body {
    --round: 13px;
    position: relative;
    /* The body's lower edge under a hovered icon is a touch darker (the icon's lift shadow and
       glow fall on it), so the drip picks that tone up at the joint and settles on surface top. */
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--zuno-color-surface-top) 70%, var(--zuno-color-surface-solid)),
      var(--zuno-color-surface-top) 10px
    );
    clip-path: shape(
      from 0 0,
      hline to 100%,
      arc to calc(100% - var(--fillet)) var(--fillet) of var(--fillet),
      vline to calc(100% - var(--round)),
      arc to calc(100% - var(--fillet) - var(--round)) 100% of var(--round) cw,
      hline to calc(var(--fillet) + var(--round)),
      arc to var(--fillet) calc(100% - var(--round)) of var(--round) cw,
      vline to var(--fillet),
      arc to 0 0 of var(--fillet),
      close
    );
  }
  .drip .tip-body::after {
    content: '';
    position: absolute;
    inset: 0;
    background: var(--zuno-color-highlight);
    clip-path: shape(
      evenodd from 0 0,
      hline to 100%,
      arc to calc(100% - var(--fillet)) var(--fillet) of var(--fillet),
      vline to calc(100% - var(--round)),
      arc to calc(100% - var(--fillet) - var(--round)) 100% of var(--round) cw,
      hline to calc(var(--fillet) + var(--round)),
      arc to var(--fillet) calc(100% - var(--round)) of var(--round) cw,
      vline to var(--fillet),
      arc to 0 0 of var(--fillet),
      close,
      move to 0 -1px,
      hline to 100%,
      arc to calc(100% - var(--fillet) - 1px) var(--fillet) of calc(var(--fillet) + 1px),
      vline to calc(100% - var(--round)),
      arc to calc(100% - var(--fillet) - var(--round)) calc(100% - 1px) of calc(var(--round) - 1px) cw,
      hline to calc(var(--fillet) + var(--round)),
      arc to calc(var(--fillet) + 1px) calc(100% - var(--round)) of calc(var(--round) - 1px) cw,
      vline to var(--fillet),
      arc to 0 -1px of calc(var(--fillet) + 1px),
      close
    );
  }
  @keyframes drip-in {
    from {
      transform: translateY(-100%);
    }
  }
  /* T3: a small glass capsule in the dock's material. */
  .capsule .tip-body {
    border-radius: 15px;
    background:
      linear-gradient(to bottom, transparent 40%, var(--zuno-color-sheen)),
      linear-gradient(to bottom, var(--zuno-color-surface-top), var(--zuno-color-surface-solid));
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 6px 16px var(--zuno-color-shadow);
  }
  .capsule {
    animation: capsule-in var(--zuno-motion-duration-fast) var(--zuno-motion-easing-spring);
  }
  @keyframes capsule-in {
    from {
      opacity: 0;
      transform: scale(0.6);
    }
  }

  /* T4: the name inside the dock, under the icon; the neighbours slide aside to make room. */
  .slot {
    translate: var(--push, 0px) 0;
  }
  .apps.inline .slot {
    transition:
      background-color var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      translate var(--zuno-motion-duration-faster) var(--zuno-motion-easing-enter);
  }
  .apps.inline .slot .slot-icon,
  .apps.inline .slot:hover .slot-icon {
    scale: 1;
    transition:
      scale var(--zuno-motion-duration-faster) var(--zuno-motion-easing-enter),
      translate var(--zuno-motion-duration-faster) var(--zuno-motion-easing-enter),
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard),
      filter var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .apps.inline .slot.labelled .slot-icon {
    translate: 0 -4px;
  }
  .apps.inline .slot.near .slot-icon {
    scale: 0.88;
    opacity: 0.75;
  }
  .apps.inline .slot.labelled .indicator,
  .apps.inline .slot.near .indicator {
    opacity: 0;
  }
  .inline-label {
    position: absolute;
    left: 50%;
    bottom: 1px;
    max-width: 64px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 10px;
    line-height: 12px;
    font-weight: var(--zuno-font-weight-semibold);
    color: var(--zuno-color-text-primary);
    pointer-events: none;
    opacity: 0;
    translate: -50% 3px;
    transition:
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-exit),
      translate var(--zuno-motion-duration-faster) var(--zuno-motion-easing-exit);
  }
  .slot.labelled .inline-label {
    opacity: 1;
    translate: -50% 0;
    transition:
      opacity var(--zuno-motion-duration-faster) var(--zuno-motion-easing-enter),
      translate var(--zuno-motion-duration-faster) var(--zuno-motion-easing-enter);
  }

  /* T5: rich card after a rest on an app; window previews are live DWM thumbnails drawn over the
     placeholders. */
  .card {
    position: absolute;
    box-sizing: border-box;
    min-width: 232px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    border-radius: 12px;
    color: var(--zuno-color-text-primary);
    background:
      linear-gradient(to bottom, transparent 60%, var(--zuno-color-sheen)),
      linear-gradient(to bottom, var(--zuno-color-surface-top), var(--zuno-color-surface-solid));
    box-shadow:
      inset 0 0 0 1px var(--zuno-color-card-stroke),
      inset 0 1px 0 var(--zuno-color-highlight),
      0 12px 28px var(--zuno-color-shadow);
    transform-origin: 50% 0;
    transition: left var(--zuno-motion-duration-fast) var(--zuno-motion-easing-enter);
    animation: card-in var(--zuno-motion-duration-normal) var(--zuno-motion-easing-enter);
  }
  @keyframes card-in {
    from {
      opacity: 0;
      transform: scale(0.94);
    }
  }
  .card-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .card-head .text {
    max-width: 300px;
  }
  .card-name {
    font-size: 13px;
    font-weight: var(--zuno-font-weight-semibold);
  }
  .previews {
    display: flex;
    gap: 12px;
  }
  .preview {
    width: 128px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    border-radius: 6px;
  }
  .thumb {
    height: 72px;
    border-radius: 6px;
    background: var(--zuno-color-well);
    box-shadow: inset 0 0 0 1px var(--zuno-color-card-stroke);
    transition: box-shadow var(--zuno-motion-duration-faster) var(--zuno-motion-easing-standard);
  }
  .preview:hover .thumb,
  .preview:focus-visible .thumb {
    box-shadow: inset 0 0 0 2px var(--zuno-color-accent);
  }
  .caption {
    font-size: 10px;
    line-height: 13px;
    color: var(--zuno-color-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .more {
    font-size: 10px;
    color: var(--zuno-color-text-secondary);
  }
  .card-actions {
    display: flex;
    gap: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--zuno-color-card-stroke);
  }
  .action {
    height: 26px;
    padding: 0 9px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    border-radius: var(--zuno-radius-control);
    background: var(--zuno-color-subtle-hover);
  }
  :global(:root[data-motion='off']) .tooltip,
  :global(:root[data-motion='off']) .card,
  :global(:root[data-motion='off']) .content.on :is(.open, .slot, .add, .well) {
    animation: none;
  }
  :global(:root[data-motion='off']) .tip-frame,
  :global(:root[data-motion='off']) .tip-body,
  :global(:root[data-motion='off']) .slot-icon,
  :global(:root[data-motion='off']) .add :global(.glyph),
  :global(:root[data-motion='off']) .open :global(.glyph) {
    transition: none;
  }
</style>
