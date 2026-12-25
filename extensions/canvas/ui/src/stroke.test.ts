import { describe, expect, it } from "vitest";
import { STROKE_GUARD, StrokeGate } from "./stroke";

const el = (id: string, version: number) => ({ id, version });

describe("the Trait en cours", () => {
  it("lets what the others save through when no stroke is under way", () => {
    const gate = new StrokeGate();
    expect(gate.holding).toBe(false);
    expect(gate.receive([el("a", 2)], "#fff", 4)).toBe(false);
    expect(gate.penUp()).toBeNull();
  });

  it("holds what the others save from the press to the lift, then gives it out once", () => {
    const gate = new StrokeGate();
    gate.penDown(0);
    expect(gate.holding).toBe(true);
    expect(gate.receive([el("a", 2), el("b", 1)], null, 7)).toBe(true);
    expect(gate.receive([el("c", 3)], "#000", 8)).toBe(true);
    expect(gate.penUp()).toEqual({
      elements: [el("a", 2), el("b", 1), el("c", 3)],
      background: "#000",
      version: 8,
    });
    expect(gate.holding).toBe(false);
    // Given out: the next stroke starts empty.
    gate.penDown(10);
    expect(gate.penUp()).toBeNull();
  });

  it("keeps the latest copy of each Element received, never an older version", () => {
    const gate = new StrokeGate();
    gate.penDown(0);
    gate.receive([el("a", 2)]);
    gate.receive([el("b", 1), el("a", 5)]);
    gate.receive([el("a", 4)]);
    gate.receive([el("b", 1)]);
    expect(gate.penUp()?.elements).toEqual([el("a", 5), el("b", 1)]);
  });

  it("keeps the highest version of the scene and the latest background", () => {
    const gate = new StrokeGate();
    gate.penDown(0);
    gate.receive([], "#111", 9);
    gate.receive([el("a", 1)], null, 8);
    gate.receive([], null, Number.NaN);
    expect(gate.penUp()).toEqual({ elements: [el("a", 1)], background: "#111", version: 9 });
  });

  it("is not restarted by a second press while a stroke is held", () => {
    const gate = new StrokeGate();
    gate.penDown(0);
    gate.penDown(STROKE_GUARD - 1);
    expect(gate.guardDue(STROKE_GUARD)).toBe(true);
  });

  it("asks for a save of a stroke held STROKE_GUARD ms, then STROKE_GUARD ms after each one", () => {
    const gate = new StrokeGate();
    expect(gate.guardDue(STROKE_GUARD * 3)).toBe(false);
    expect(gate.guardIn(0)).toBeNull();
    gate.penDown(1000);
    expect(gate.guardIn(1000)).toBe(STROKE_GUARD);
    expect(gate.guardIn(1000 + STROKE_GUARD + 50)).toBe(0);
    expect(gate.guardDue(1000 + STROKE_GUARD - 1)).toBe(false);
    expect(gate.guardDue(1000 + STROKE_GUARD)).toBe(true);
    gate.guarded(1000 + STROKE_GUARD);
    expect(gate.guardDue(1000 + STROKE_GUARD * 2 - 1)).toBe(false);
    expect(gate.guardDue(1000 + STROKE_GUARD * 2)).toBe(true);
    // Saved by the guard, the stroke still holds what the others save.
    expect(gate.receive([el("a", 1)])).toBe(true);
    gate.penUp();
    expect(gate.guardDue(1000 + STROKE_GUARD * 5)).toBe(false);
    gate.guarded(0);
    expect(gate.holding).toBe(false);
  });
});
