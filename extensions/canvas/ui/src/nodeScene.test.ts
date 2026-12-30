// The Nodes de canvas in the scene (CAN-6): the zoom under which a node shows
// its name and state only, whether it is on screen, which Elements are copies
// to give a node of their own, which deletions ask first, which are refused.
import { describe, expect, it } from "vitest";
import type { CanvasNode } from "./api";
import {
  COMPACT_BELOW,
  deletionsRefused,
  deletionsToConfirm,
  isCompact,
  onScreen,
  runningFor,
  unknownElements,
} from "./nodeScene";

const node = (id: string, state: CanvasNode["state"]): CanvasNode => ({
  id,
  canvas_id: "c1",
  kind: "agent",
  name: id,
  folder: null,
  config: { harness: null, model: null, effort: null, prompt: null },
  state,
  session: null,
  link: `pdo-canvas-node:${id}`,
  created_at: "",
  created_by: "",
  updated_at: "",
});

const element = (id: string, nodeId: string, isDeleted = false) => ({
  id,
  type: "embeddable",
  link: `pdo-canvas-node:${nodeId}`,
  isDeleted,
});

describe("a node under the zoom", () => {
  it("shows its name and state only under 50 %", () => {
    expect(COMPACT_BELOW).toBe(0.5);
    expect(isCompact(0.49)).toBe(true);
    expect(isCompact(0.5)).toBe(false);
    expect(isCompact(1.2)).toBe(false);
  });

  it("is on screen when it crosses the view, a margin around it", () => {
    // A view of 1000×800 px at 100 %, scrolled by (0, 0): the scene from (0, 0) to (1000, 800).
    const view = { zoom: { value: 1 }, scrollX: 0, scrollY: 0, width: 1000, height: 800 };
    const at = (x: number, y: number) => ({ x, y, width: 600, height: 400 });
    expect(onScreen(at(100, 100), view)).toBe(true);
    expect(onScreen(at(900, 700), view)).toBe(true);
    expect(onScreen(at(1100, 0), view)).toBe(true); // within the margin (a quarter of the view)
    expect(onScreen(at(1400, 0), view)).toBe(false);
    expect(onScreen(at(-1000, 0), view)).toBe(false);
    expect(onScreen(at(0, -700), view)).toBe(false);
    // Scrolled right by 2000 scene units (scrollX -2000): the scene from x 2000.
    expect(onScreen(at(2100, 100), { ...view, scrollX: -2000 })).toBe(true);
    expect(onScreen(at(100, 100), { ...view, scrollX: -2000 })).toBe(false);
    // At 25 %, the same view holds four times more scene.
    expect(onScreen(at(3500, 100), { ...view, zoom: { value: 0.25 } })).toBe(true);
  });
});

describe("a node copied", () => {
  const nodes = new Map([
    ["n1", node("n1", "running")],
    ["n2", node("n2", "ended")],
    ["n7", node("n7", "not_started")],
  ]);

  it("is an Element showing a node shown elsewhere, or of another canvas: pasted, duplicated", () => {
    const shown = new Map([
      ["e1", "n1"],
      ["e2", "n2"],
    ]);
    const elements = [
      element("e1", "n1"),
      element("e2", "n2"),
      element("e3", "n1"), // Ctrl+D of e1
      element("e4", "n9"), // pasted from another canvas
      element("e5", "n2", true), // pasted then undone
      { id: "r1", type: "rectangle", isDeleted: false, link: null },
    ];
    expect(unknownElements(elements, shown, new Set(), nodes)).toEqual({
      copies: [
        { element: "e3", node: "n1" },
        { element: "e4", node: "n9" },
      ],
      owned: [],
    });
    // A copy under way is not made twice.
    expect(unknownElements(elements, shown, new Set(["e3"]), nodes).copies).toEqual([{ element: "e4", node: "n9" }]);
  });

  it("is copied again when a redo brings it back with the link it had before its copy", () => {
    const shown = new Map([
      ["e1", "n1"],
      ["e3", "n7"],
    ]);
    expect(unknownElements([element("e1", "n1"), element("e3", "n1")], shown, new Set(), nodes).copies).toEqual([
      { element: "e3", node: "n1" },
    ]);
  });

  it("is no copy when it is the only Element left showing its node: an undo gave it back", () => {
    // Alt+drag undone: the Element moved shows its node again, the one left behind is gone.
    const shown = new Map([
      ["e1", "n7"],
      ["e2", "n1"],
    ]);
    expect(unknownElements([element("e1", "n1"), element("e2", "n1", true)], shown, new Set(), nodes)).toEqual({
      copies: [],
      owned: [{ element: "e1", node: "n1" }],
    });
  });
});

describe("a node deleted", () => {
  const nodes = new Map([
    ["n1", node("n1", "running")],
    ["n2", node("n2", "ended")],
    ["n3", node("n3", "awaiting_user")],
    ["n4", node("n4", "not_started")],
  ]);
  const before = new Map(
    [
      element("e1", "n1"),
      element("e2", "n2"),
      element("e3", "n3"),
      element("e4", "n4"),
    ].map((e) => [e.id, e]),
  );

  it("asks first when it holds a session that would end", () => {
    const after = [
      element("e1", "n1", true),
      element("e2", "n2", true),
      element("e3", "n3", true),
      element("e4", "n4", true),
    ];
    expect(deletionsToConfirm(after, before, nodes)).toEqual([
      { element: "e1", node: "n1" },
      { element: "e3", node: "n3" },
    ]);
  });

  it("asks too when its Element left the scene (a file opened in its place)", () => {
    const after = [{ id: "r1", type: "rectangle", isDeleted: false, link: null }];
    expect(deletionsToConfirm(after, before, nodes)).toEqual([
      { element: "e1", node: "n1" },
      { element: "e3", node: "n3" },
    ]);
  });

  it("does not ask for an Element deleted already, nor for one whose node another Element still shows", () => {
    const after = [element("e1", "n1", true), element("e5", "n1")];
    expect(deletionsToConfirm(after, new Map([["e1", element("e1", "n1")]]), nodes)).toEqual([]);
    expect(deletionsToConfirm([element("e1", "n1", true)], new Map([["e1", element("e1", "n1", true)]]), nodes)).toEqual(
      [],
    );
    // A deletion it does not know of the Element before (another browser's): not this browser's to ask.
    expect(deletionsToConfirm([element("e9", "n1", true)], new Map(), nodes)).toEqual([]);
  });
});

describe("how long a node runs", () => {
  const now = new Date("2026-10-29T12:00:00Z");
  it("reads in minutes, then hours", () => {
    expect(runningFor("2026-10-29T11:59:40Z", now)).toBe("<1 min");
    expect(runningFor("2026-10-29T11:12:00Z", now)).toBe("48 min");
    expect(runningFor("2026-10-29T09:46:00Z", now)).toBe("2 h 14 min");
    expect(runningFor("2026-10-29T10:00:00Z", now)).toBe("2 h");
    expect(runningFor("2026-10-26T10:00:00Z", now)).toBe("3 d");
  });
});

describe("deleting the Element of a node the caller may not open", () => {
  const nodes = new Map<string, CanvasNode>([
    ["n1", { ...node("n1", "running"), kind: "terminal" }],
    ["n2", { ...node("n2", "not_started"), kind: "terminal" }],
    ["n3", node("n3", "running")],
  ]);
  const before = new Map([element("e1", "n1"), element("e2", "n2"), element("e3", "n3")].map((e) => [e.id, e]));
  const terminals = (n: CanvasNode) => (n.kind === "terminal" ? "Ask a Maintainer." : undefined);

  it("is refused, whatever the node's state, with the refusal's sentence", () => {
    const after = [element("e1", "n1", true), element("e2", "n2", true), element("e3", "n3", true)];
    expect(deletionsRefused(after, before, nodes, terminals)).toEqual([
      { element: "e1", node: "n1", refusal: "Ask a Maintainer." },
      { element: "e2", node: "n2", refusal: "Ask a Maintainer." },
    ]);
  });

  it("is refused when its Element left the scene too, and not for a deletion seen already", () => {
    expect(deletionsRefused([], before, nodes, terminals).map((r) => r.element)).toEqual(["e1", "e2"]);
    const deleted = new Map([["e1", element("e1", "n1", true)]]);
    expect(deletionsRefused([element("e1", "n1", true)], deleted, nodes, terminals)).toEqual([]);
  });

  it("is not refused to who may open it", () => {
    expect(deletionsRefused([element("e1", "n1", true)], before, nodes, () => undefined)).toEqual([]);
  });
});
