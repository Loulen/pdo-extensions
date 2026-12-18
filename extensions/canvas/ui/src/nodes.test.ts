// The Nodes de canvas outside React (CAN-5): the link of their Element, what
// their form sends, how a refusal reads, how they show on the image.
import { afterEach, describe, expect, it, vi } from "vitest";
import type { CanvasNode } from "./api";
import { activatedByClick, centeredScroll, elementId, NODE_MIN_SIZE, NODE_SIZE, posedRect, formToSend, harnessLine, isNodeElement, nodeIdOf, nodeLink, refusalText } from "./nodes";
import { nodesAsFrames } from "./sceneNodes";
import { forImage } from "./render";

const node = (extra: Partial<CanvasNode> = {}): CanvasNode => ({
  id: "n1",
  canvas_id: "c1",
  kind: "agent",
  name: "Infra",
  folder: null,
  config: { harness: null, model: null, effort: null, prompt: null },
  state: "not_started",
  session: null,
  link: "pdo-canvas-node:n1",
  created_at: "",
  created_by: "",
  updated_at: "",
  ...extra,
});

describe("the nodes of a canvas", () => {
  it("are the embeddables whose link names a node", () => {
    expect(nodeLink("n1")).toBe("pdo-canvas-node:n1");
    expect(nodeIdOf("pdo-canvas-node:n1")).toBe("n1");
    expect(nodeIdOf("pdo-canvas-node:")).toBeNull();
    expect(nodeIdOf("https://youtu.be/x")).toBeNull();
    expect(nodeIdOf(null)).toBeNull();
    expect(isNodeElement({ type: "embeddable", link: "pdo-canvas-node:n1" })).toBe(true);
    expect(isNodeElement({ type: "rectangle", link: "pdo-canvas-node:n1" })).toBe(false);
    expect(isNodeElement({ type: "embeddable", link: "https://example.com" })).toBe(false);
  });

  it("send their form: the default folder as null, a Terminal without configuration", () => {
    const values = { name: " Infra ", folder: "  ", harness: "claude", model: null, effort: "", prompt: "  " };
    expect(formToSend("agent", values)).toEqual({
      name: "Infra",
      folder: null,
      harness: "claude",
      model: null,
      effort: null,
      prompt: null,
    });
    expect(formToSend("terminal", { ...values, folder: "/srv" })).toEqual({ name: "Infra", folder: "/srv" });
  });

  it("say a full Cap in the design's words, any other refusal as the daemon said it", () => {
    expect(refusalText({ slug: "session_cap", message: "session cap reached (20/20 live sessions)" })).toBe(
      "Session cap reached (20 / 20). Terminate a session, or raise the cap in Settings.",
    );
    expect(refusalText({ message: "session cap reached" })).toBe(
      "Session cap reached. Terminate a session, or raise the cap in Settings.",
    );
    expect(refusalText({ slug: "operation_refused", message: "missing right" })).toBe("missing right");
  });

  it("read their harness and model, the instance's defaults where they set none", () => {
    const catalog = { harnesses: [], defaultHarness: "claude", defaultModels: { claude: "sonnet" } };
    expect(harnessLine(node(), catalog)).toBe("claude · sonnet");
    expect(harnessLine(node({ config: { harness: "pi", model: "x", effort: null, prompt: null } }), catalog)).toBe("pi · x");
    expect(harnessLine(node(), null)).toBeNull();
    const unset = { harnesses: [], defaultHarness: null, defaultModels: {} };
    expect(harnessLine(node(), unset)).toBe("claude");
    expect(harnessLine(node({ kind: "terminal" }), catalog)).toBe("shell");
  });

  it("activate their terminal on a short click anywhere in their body, off a resize handle, selected or not", () => {
    const element = { type: "embeddable", link: "pdo-canvas-node:n1", x: 0, y: 0, width: 600, height: 300 };
    const click = { element, at: { x: 300, y: 150 }, dragged: false, ms: 120, modifiers: false, resizing: false };
    expect(activatedByClick(click)).toBe(true);
    // Anywhere in the body: a corner, each edge.
    expect(activatedByClick({ ...click, at: { x: 5, y: 5 } })).toBe(true);
    expect(activatedByClick({ ...click, at: { x: 20, y: 280 } })).toBe(true);
    expect(activatedByClick({ ...click, at: { x: 0, y: 150 } })).toBe(true);
    expect(activatedByClick({ ...click, at: { x: 600, y: 150 } })).toBe(true);
    expect(activatedByClick({ ...click, at: { x: 300, y: 300 } })).toBe(true);
    // Outside the box: the node selected before, clicked elsewhere.
    expect(activatedByClick({ ...click, at: { x: -10, y: 150 } })).toBe(false);
    expect(activatedByClick({ ...click, at: { x: 300, y: 301 } })).toBe(false);
    // A short click on a resize handle stays inert.
    expect(activatedByClick({ ...click, at: { x: 600, y: 300 }, resizing: true })).toBe(false);
    expect(activatedByClick({ ...click, dragged: true })).toBe(false);
    expect(activatedByClick({ ...click, ms: 400 })).toBe(false);
    expect(activatedByClick({ ...click, modifiers: true })).toBe(false);
    expect(activatedByClick({ ...click, element: { ...element, type: "rectangle" } })).toBe(false);
    expect(activatedByClick({ ...click, element: null })).toBe(false);
  });

  it("show on the image as a frame bearing their name", () => {
    const embeddable = {
      id: "e1",
      type: "embeddable",
      link: "pdo-canvas-node:n1",
      x: 100,
      y: 50,
      width: 600,
      height: 400,
    };
    const rectangle = { id: "r1", type: "rectangle", link: null, x: 0, y: 0, width: 10, height: 10 };
    const drawn = nodesAsFrames([rectangle, embeddable], new Map([["n1", "Infra"]]));
    expect(drawn.map((e) => [e.id, e.type])).toEqual([
      ["r1", "rectangle"],
      ["e1", "rectangle"],
      ["e1-name", "text"],
    ]);
    expect(drawn[1]).toMatchObject({ x: 100, y: 50, width: 600, height: 400, link: null });
    expect(drawn[2]).toMatchObject({ text: "Infra", x: 112, y: 60 });
    // Through the image's entry point, an unknown node keeps a name.
    expect(forImage([embeddable])[1]).toMatchObject({ text: "Node" });
  });

  it("are centred in the part of the view the drawer leaves", () => {
    const node = { x: 100, y: 200, width: 600, height: 400 };
    // Without a drawer: the node's centre (400, 400) at the view's centre (600, 400).
    expect(centeredScroll(node, { width: 1200, height: 800, zoom: 1 })).toEqual({ scrollX: 200, scrollY: 0 });
    // A 400 px drawer at the right: at the centre of the 800 px left of it.
    expect(centeredScroll(node, { width: 1200, height: 800, zoom: 1 }, 400)).toEqual({ scrollX: 0, scrollY: 0 });
    // At 50 %: a screen pixel is two canvas units.
    expect(centeredScroll(node, { width: 1200, height: 800, zoom: 0.5 }, 400)).toEqual({ scrollX: 400, scrollY: 400 });
  });
});

describe("elementId", () => {
  afterEach(() => vi.unstubAllGlobals());

  // Over plain http, off localhost (a Tailscale or LAN address), the page is no
  // secure context: the browser has no crypto.randomUUID, only getRandomValues.
  it("gives a fresh id outside a secure context", () => {
    vi.stubGlobal("crypto", { getRandomValues: globalThis.crypto.getRandomValues.bind(globalThis.crypto) });
    const a = elementId();
    const b = elementId();
    expect(a).toMatch(/^[0-9a-f]{32}$/);
    expect(a).not.toBe(b);
  });
});

describe("posedRect", () => {
  // A node is posed as Excalidraw draws a rectangle: the press is a corner,
  // the release the opposite one.
  it("spans from the press to the release", () => {
    expect(posedRect("terminal", { x: 100, y: 50 }, { x: 900, y: 650 })).toEqual({ x: 100, y: 50, width: 800, height: 600 });
  });

  it("spans backwards when dragged up and to the left", () => {
    expect(posedRect("agent", { x: 900, y: 650 }, { x: 100, y: 50 })).toEqual({ x: 100, y: 50, width: 800, height: 600 });
  });

  it("never poses smaller than the minimum, from the corner pressed", () => {
    expect(posedRect("agent", { x: 500, y: 500 }, { x: 450, y: 520 })).toEqual({
      x: 500 - NODE_MIN_SIZE.width,
      y: 500,
      width: NODE_MIN_SIZE.width,
      height: NODE_MIN_SIZE.height,
    });
  });

  it("gives a click without a drag the default size", () => {
    expect(posedRect("terminal", { x: 10, y: 20 }, { x: 12, y: 23 })).toEqual({ x: 10, y: 20, ...NODE_SIZE.terminal });
  });
});
