/**
 * Keeps a surface from reacting to the pointer while it animates. `close()` blocks pointer
 * events, hover and tooltips; `settle()` waits for the surface's animations to finish and then
 * keeps blocking until the pointer really moves, so an item that slid under a still cursor does
 * not light up.
 */
export class PointerGate {
  #state = $state<'open' | 'closed' | 'armed'>('open');
  #generation = 0;
  /** Where the pointer was at the first move after arming. */
  #anchor: { x: number; y: number } | null = null;

  /** Pointer events must stay off. */
  get blocked(): boolean {
    return this.#state !== 'open';
  }

  close(): void {
    this.#generation++;
    this.#state = 'closed';
  }

  /** Opens once every animation under `root` has finished and the pointer has moved. */
  async settle(root: Element | null | undefined): Promise<void> {
    const generation = ++this.#generation;
    this.#state = 'closed';
    // Let the style change that starts the animations land first.
    await new Promise<void>((done) => requestAnimationFrame(() => done()));
    // Looping animations (a pulse, a spinner) never finish and do not hold the gate.
    const animations = (root?.getAnimations({ subtree: true }) ?? []).filter(
      (a) => Number.isFinite(Number(a.effect?.getComputedTiming().endTime)),
    );
    await Promise.allSettled(animations.map((a) => a.finished));
    if (generation !== this.#generation) return;
    this.#anchor = null;
    this.#state = 'armed';
  }

  /**
   * `pointermove` on the window. The browser sends one move when content changes under a still
   * cursor, so the first move only records the position; a later one elsewhere opens the gate.
   */
  readonly move = (e: PointerEvent): void => {
    if (this.#state !== 'armed') return;
    const at = { x: e.screenX, y: e.screenY };
    const anchor = this.#anchor;
    this.#anchor = at;
    if (anchor && (anchor.x !== at.x || anchor.y !== at.y)) this.#state = 'open';
  };
}
