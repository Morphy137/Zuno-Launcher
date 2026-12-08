import type { TransitionConfig } from 'svelte/transition';

/** Motion tokens as the JS side of Svelte transitions; CSS animations read the same custom properties directly. */
type DurationToken = 'faster' | 'fast' | 'normal' | 'slow';
type EasingToken = 'enter' | 'exit' | 'standard' | 'spring' | 'bounce';

/** Motion is off: Personalization › Motion, or Windows' "Animation effects" when it follows them. */
const reduced = () => document.documentElement.dataset.motion === 'off';
const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

export const duration = (size: DurationToken): number =>
  reduced() ? 0 : Number.parseFloat(token(`--zuno-motion-duration-${size}`)) || 0;

/** Solves a CSS `cubic-bezier(x1, y1, x2, y2)` token into an easing function. */
export function easing(kind: EasingToken): (t: number) => number {
  const match = /cubic-bezier\(([^)]+)\)/.exec(token(`--zuno-motion-easing-${kind}`));
  const [x1, y1, x2, y2] = match ? match[1].split(',').map(Number) : [0, 0, 1, 1];
  const axis = (a: number, b: number, s: number) => 3 * a * s * (1 - s) ** 2 + 3 * b * s ** 2 * (1 - s) + s ** 3;
  return (x) => {
    if (x <= 0 || x >= 1) return x;
    let lo = 0;
    let hi = 1;
    for (let i = 0; i < 24; i++) {
      const mid = (lo + hi) / 2;
      if (axis(x1, x2, mid) < x) lo = mid;
      else hi = mid;
    }
    return axis(y1, y2, (lo + hi) / 2);
  };
}

const clamp01 = (t: number) => Math.min(1, Math.max(0, t));

/** Win11 Start-folder style: fade plus a slight scale from `start`. */
export function pop(_node: Element, params: { size: DurationToken; ease: EasingToken; start?: number }): TransitionConfig {
  const start = params.start ?? 0.96;
  return {
    duration: duration(params.size),
    easing: easing(params.ease),
    css: (t) => `opacity: ${clamp01(t)}; transform: scale(${start + (1 - start) * t});`,
  };
}

export function veil(_node: Element, params: { size: DurationToken; ease: EasingToken }): TransitionConfig {
  return { duration: duration(params.size), easing: easing(params.ease), css: (t) => `opacity: ${clamp01(t)};` };
}

/** Flyout open/close: fade, a slight rise and scale from its anchor corner. */
export function rise(_node: Element, params: { size: DurationToken; ease: EasingToken }): TransitionConfig {
  return {
    duration: duration(params.size),
    easing: easing(params.ease),
    css: (t) => `opacity: ${clamp01(t)}; transform: translateY(${(1 - t) * 6}px) scale(${0.98 + 0.02 * t});`,
  };
}

/** Side of a flyout its anchor is on: it slides in from there. */
export type AnchorSide = 'top' | 'bottom' | 'left' | 'right';

/**
 * Windows 11 flyout (menus, dropdowns, the quick flyout, pickers): fades in quickly while it
 * slides a few px out of its anchor and scales up from it (set `transform-origin` on the anchor
 * side); closing reverses it faster. No overshoot.
 */
export function flyout(
  _node: Element,
  params: { size: DurationToken; ease: EasingToken; from?: AnchorSide },
): TransitionConfig {
  const d = 8;
  const [x, y] = { top: [0, -d], bottom: [0, d], left: [-d, 0], right: [d, 0] }[params.from ?? 'top'];
  return {
    duration: duration(params.size),
    easing: easing(params.ease),
    css: (t, u) => `opacity: ${clamp01(t * 1.6)}; transform: translate(${u * x}px, ${u * y}px) scale(${0.96 + 0.04 * t});`,
  };
}

/**
 * Windows 11 Start folder: the panel grows out of `from()` (the tile it was opened from) into its
 * place and shrinks back into it on close. A uniform zoom plus a clip to the tile's shape, so the
 * content is never stretched; only transform, clip and opacity change. Without a tile it pops.
 */
export function unfold(
  node: Element,
  params: { size: DurationToken; ease: EasingToken; from: () => DOMRect | null | undefined; radius?: number },
): TransitionConfig {
  const tile = params.from();
  const box = node.getBoundingClientRect();
  if (!tile || !box.width || !box.height) return pop(node, { size: params.size, ease: params.ease, start: 0.94 });
  // The zoom that makes the panel cover the tile, then the clip that trims it to the tile.
  const s0 = Math.min(1, Math.max(tile.width / box.width, tile.height / box.height));
  const clipX = Math.max(0, (box.width - tile.width / s0) / 2);
  const clipY = Math.max(0, (box.height - tile.height / s0) / 2);
  const dx = tile.left + tile.width / 2 - (box.left + box.width / 2);
  const dy = tile.top + tile.height / 2 - (box.top + box.height / 2);
  const r0 = 8 / s0;
  const r1 = params.radius ?? 8;
  return {
    duration: duration(params.size),
    easing: easing(params.ease),
    css: (t, u) =>
      `opacity: ${clamp01(t * 3)}; ` +
      `transform: translate(${u * dx}px, ${u * dy}px) scale(${s0 + (1 - s0) * t}); ` +
      `clip-path: inset(${u * clipY}px ${u * clipX}px round ${r1 + (r0 - r1) * u}px);`,
  };
}

/** Scrim behind a dialog or folder: fades in while the content behind it softly blurs. */
export function dim(_node: Element, params: { size: DurationToken; ease: EasingToken; blur?: number }): TransitionConfig {
  const blur = params.blur ?? 0;
  return {
    duration: duration(params.size),
    easing: easing(params.ease),
    css: (t) => `opacity: ${clamp01(t)};${blur ? ` backdrop-filter: blur(${(t * blur).toFixed(2)}px);` : ''}`,
  };
}

/** View switch: fade plus a short slide from (`dx`, `dy`) px. */
export function shift(
  _node: Element,
  params: { size: DurationToken; ease: EasingToken; dx?: number; dy?: number },
): TransitionConfig {
  const { dx = 0, dy = 0 } = params;
  return {
    duration: duration(params.size),
    easing: easing(params.ease),
    css: (t) => `opacity: ${clamp01(t)}; transform: translate(${(1 - t) * dx}px, ${(1 - t) * dy}px);`,
  };
}

/**
 * Click feedback: one soft press-and-settle of `el` (down to 92 %, back to rest, no overshoot).
 * It animates `transform`, so it composes with a hover `scale`; a new click restarts it.
 */
export function pressBounce(el: Element | null | undefined): void {
  const ms = duration('normal');
  if (!el || !ms) return;
  for (const a of el.getAnimations()) if (a.id === 'press') a.cancel();
  const press = el.animate(
    [
      { transform: 'none', easing: token('--zuno-motion-easing-standard') },
      { transform: 'scale(0.92)', offset: 0.35, easing: token('--zuno-motion-easing-enter') },
      { transform: 'none' },
    ],
    { duration: ms },
  );
  press.id = 'press';
}
