/** Spatial keyboard navigation over every visible `[data-nav]` element inside `root`. */
export type Direction = 'up' | 'down' | 'left' | 'right';

interface Candidate {
  el: HTMLElement;
  cx: number;
  cy: number;
  h: number;
}

function candidates(root: HTMLElement): Candidate[] {
  return [...root.querySelectorAll<HTMLElement>('[data-nav]')]
    .filter((el) => !el.closest('[inert]'))
    .map((el) => ({ el, rect: el.getBoundingClientRect() }))
    .filter(({ rect }) => rect.width > 0 && rect.height > 0)
    .map(({ el, rect }) => ({ el, cx: rect.left + rect.width / 2, cy: rect.top + rect.height / 2, h: rect.height }));
}

/** Focuses the nearest element in `direction` from the focused one; returns whether focus moved. */
export function moveFocus(root: HTMLElement, direction: Direction): boolean {
  const all = candidates(root);
  const current = all.find((c) => c.el === document.activeElement);
  if (!current) {
    all[0]?.el.focus();
    return all.length > 0;
  }
  const vertical = direction === 'up' || direction === 'down';
  let best: { el: HTMLElement; score: number } | undefined;
  for (const c of all) {
    if (c.el === current.el) continue;
    const dx = c.cx - current.cx;
    const dy = c.cy - current.cy;
    const sameRow = Math.abs(dy) < current.h / 2;
    let score: number;
    if (vertical) {
      if (direction === 'down' ? dy <= current.h / 2 : dy >= -current.h / 2) continue;
      // Nearest row first, then nearest column.
      score = Math.abs(dy) * 1000 + Math.abs(dx);
    } else {
      if (!sameRow || (direction === 'right' ? dx <= 1 : dx >= -1)) continue;
      score = Math.abs(dx);
    }
    if (!best || score < best.score) best = { el: c.el, score };
  }
  best?.el.focus();
  best?.el.scrollIntoView({ block: 'nearest' });
  return best !== undefined;
}

export const arrowDirections: Record<string, Direction> = {
  ArrowUp: 'up',
  ArrowDown: 'down',
  ArrowLeft: 'left',
  ArrowRight: 'right',
};
