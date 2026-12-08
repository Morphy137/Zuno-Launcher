/**
 * Drag to reorder a vertical list, with the feel of the Pinned grid: a 5 px threshold, the
 * dragged item follows the pointer while the others reflow (the list animates them with
 * `animate:flip`), and the order is committed on drop. Items are the container's children with
 * `data-sort-key`, stacked in a flex column. Nothing runs between pointer events.
 */
const DRAG_THRESHOLD = 5;
/** Distance from the container's top or bottom edge where a drag scrolls it. */
const EDGE = 28;

interface Drag {
  key: string;
  pointerId: number;
  from: number;
  startX: number;
  startY: number;
  /** Pointer offset inside the item when the drag started. */
  grabY: number;
  /** Pointer position in the container's content (scroll included). */
  y: number;
  active: boolean;
}

export class VerticalSort {
  /** Provisional order while dragging, and until the saved order arrives. */
  order = $state<string[] | null>(null);
  drag = $state<Drag | null>(null);
  /** Swallows the click that ends a drag. */
  #justDragged = false;

  constructor(
    private readonly keys: () => string[],
    private readonly commit: (key: string, to: number) => void,
  ) {}

  /** `items` in the provisional order. */
  shown<T>(items: T[], keyOf: (item: T) => string): T[] {
    if (!this.order) return items;
    const byKey = new Map(items.map((i) => [keyOf(i), i]));
    const ordered = this.order.flatMap((k) => byKey.get(k) ?? []);
    return ordered.length === items.length ? ordered : items;
  }

  /** The saved order arrived (or changed elsewhere): drop the provisional one. */
  settle(): void {
    if (!this.drag?.active) this.order = null;
  }

  get active(): boolean {
    return !!this.drag?.active;
  }

  isDragging(key: string): boolean {
    return !!this.drag?.active && this.drag.key === key;
  }

  start(e: PointerEvent, key: string, container: HTMLElement): void {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest('input, textarea, select, [contenteditable="true"]')) return;
    const item = (e.currentTarget as HTMLElement).getBoundingClientRect();
    this.drag = {
      key,
      pointerId: e.pointerId,
      from: this.keys().indexOf(key),
      startX: e.clientX,
      startY: e.clientY,
      grabY: e.clientY - item.top,
      y: this.#contentY(e, container),
      active: false,
    };
  }

  move(e: PointerEvent, container: HTMLElement): void {
    const drag = this.drag;
    if (!drag || e.pointerId !== drag.pointerId) return;
    if (!drag.active) {
      if (Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) < DRAG_THRESHOLD) return;
      drag.active = true;
      this.order = this.keys();
      container.setPointerCapture(e.pointerId);
    }
    this.#autoScroll(e, container);
    drag.y = this.#contentY(e, container);
    const layout = this.#layout(container);
    const height = layout.heights.get(drag.key) ?? 0;
    // The slot whose middle the dragged item's centre has passed.
    const centre = drag.y - drag.grabY + height / 2;
    const others = this.order!.filter((k) => k !== drag.key);
    let top = layout.start;
    let target = others.length;
    for (const [i, key] of others.entries()) {
      const h = layout.heights.get(key) ?? 0;
      if (centre < top + h / 2) {
        target = i;
        break;
      }
      top += h + layout.gap;
    }
    if (this.order!.indexOf(drag.key) !== target) {
      others.splice(target, 0, drag.key);
      this.order = others;
    }
  }

  end(e: PointerEvent): void {
    const drag = this.drag;
    if (!drag || e.pointerId !== drag.pointerId) return;
    this.drag = null;
    if (!drag.active) return;
    this.#justDragged = true;
    setTimeout(() => (this.#justDragged = false), 0);
    const to = this.order?.indexOf(drag.key) ?? drag.from;
    if (to !== drag.from && to >= 0) this.commit(drag.key, to);
    else this.order = null;
  }

  /** Call from `onclickcapture` on the container. */
  swallowClick(e: MouseEvent): void {
    if (this.#justDragged) {
      e.stopPropagation();
      e.preventDefault();
    }
  }

  /** Vertical offset of the dragged item from its slot, for `transform`. */
  offset(key: string, container: HTMLElement | undefined): number | null {
    const drag = this.drag;
    if (!drag?.active || drag.key !== key || !container || !this.order) return null;
    // The slot's place is computed from the provisional order, not read from the DOM, which may
    // not have reflowed yet.
    const layout = this.#layout(container);
    let top = layout.start;
    for (const k of this.order) {
      if (k === key) break;
      top += (layout.heights.get(k) ?? 0) + layout.gap;
    }
    return drag.y - drag.grabY - top;
  }

  /** Item heights, the gap between items and where the first one starts (container px). */
  #layout(container: HTMLElement) {
    const style = getComputedStyle(container);
    const heights = new Map<string, number>();
    for (const el of container.children) {
      if (el instanceof HTMLElement && el.dataset.sortKey) heights.set(el.dataset.sortKey, el.offsetHeight);
    }
    return {
      heights,
      gap: Number.parseFloat(style.rowGap) || 0,
      start: Number.parseFloat(style.paddingTop) || 0,
    };
  }

  #contentY(e: PointerEvent, container: HTMLElement): number {
    return e.clientY - container.getBoundingClientRect().top + container.scrollTop;
  }

  /** Scrolls a few px per pointer move near an edge (no timer). */
  #autoScroll(e: PointerEvent, container: HTMLElement): void {
    if (container.scrollHeight <= container.clientHeight) return;
    const rect = container.getBoundingClientRect();
    if (e.clientY < rect.top + EDGE) container.scrollTop -= 8;
    else if (e.clientY > rect.bottom - EDGE) container.scrollTop += 8;
  }
}
