// The Trait en cours stays local (ADR-0013): from the press to the lift of a
// stroke drawn by hand, the board neither saves nor applies what the others
// save. The Elements received meanwhile wait here, the latest of each id; at
// the lift they come out, to apply once the stroke's own save is sent. A
// stroke held longer than STROKE_GUARD ms is saved anyway, and again every
// STROKE_GUARD ms while it is held: a tab closed in the middle of it loses
// nothing. Pure, outside Excalidraw: the board says when the pen goes down
// and up, and gives the time.

/** How long a stroke is held before it is saved anyway, in ms. */
export const STROKE_GUARD = 10_000;

/** What came from the others during a stroke: to apply at its lift. */
export interface Held<E> {
  /** The latest copy received of each Element, in the order they first came. */
  elements: E[];
  /** The latest background received; `null` when none changed. */
  background: string | null;
  /** The highest version of the scene received; `null` when none said one. */
  version: number | null;
}

export class StrokeGate<E extends { id: string; version: number }> {
  /** When the last save of the stroke under way went (its press, at first); `null`: no stroke. */
  private savedAt: number | null = null;
  private elements = new Map<string, E>();
  private background: string | null = null;
  private version: number | null = null;

  /** Whether a stroke is under way. */
  get holding(): boolean {
    return this.savedAt !== null;
  }

  /** The pen went down with the freehand tool at `now` (ms). A press while a stroke is held changes nothing. */
  penDown(now: number): void {
    if (this.savedAt === null) this.savedAt = now;
  }

  /**
   * Elements the others saved, the background when it changed, the version
   * of the scene they make: held when a stroke is under way (`true`), to
   * apply now otherwise (`false`).
   */
  receive(elements: readonly E[], background: string | null = null, version: number | null = null): boolean {
    if (this.savedAt === null) return false;
    for (const e of elements) {
      const held = this.elements.get(e.id);
      // Relayed in order: the later copy wins, unless it is an older version.
      if (!held || e.version >= held.version) this.elements.set(e.id, e);
    }
    if (background !== null) this.background = background;
    if (version !== null && Number.isFinite(version)) this.version = Math.max(this.version ?? version, version);
    return true;
  }

  /** How long until the stroke under way is saved anyway, in ms (0: now); `null` when none is. */
  guardIn(now: number): number | null {
    return this.savedAt === null ? null : Math.max(0, this.savedAt + STROKE_GUARD - now);
  }

  /** Whether the stroke under way has been held STROKE_GUARD ms since its press, or its last save. */
  guardDue(now: number): boolean {
    return this.guardIn(now) === 0;
  }

  /** The stroke under way was saved at `now`: the guard counts again from there. */
  guarded(now: number): void {
    if (this.savedAt !== null) this.savedAt = now;
  }

  /** The pen went up (or the stroke was cancelled): what was held, to apply; `null` when nothing was. */
  penUp(): Held<E> | null {
    if (this.savedAt === null) return null;
    this.savedAt = null;
    const held: Held<E> = { elements: [...this.elements.values()], background: this.background, version: this.version };
    this.elements = new Map();
    this.background = null;
    this.version = null;
    return held.elements.length === 0 && held.background === null && held.version === null ? null : held;
  }
}
