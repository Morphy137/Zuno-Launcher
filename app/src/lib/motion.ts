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
