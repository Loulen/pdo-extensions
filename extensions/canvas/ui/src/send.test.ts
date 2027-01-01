import { describe, expect, it } from "vitest";
import type { SendTarget } from "./api";
import { aNode } from "./test/nodeBoard";
import {
  canSend,
  inOrder,
  isSendShortcut,
  onNodeFocus,
  requestNodeFocus,
  selectionText,
  selectionToSend,
  sendGroups,
  sentText,
  takeNodeFocus,
} from "./send";

const target = (id: string, name: string, canvas: string, canvasName = canvas): SendTarget => ({
  ...aNode({ id, name, canvas_id: canvas, state: "running" }),
  canvas_name: canvasName,
});

describe("the list of « Send to node »", () => {
  const targets = [
    target("n1", "DB migration", "c2", "Sign-up revamp"),
    target("n2", "Sign-up agent", "c1", "Agent cockpit"),
    target("n3", "Infra agent", "c1", "Agent cockpit"),
    target("n4", "Reviewer", "c3", "Canvas architecture"),
    target("n5", "Infra (prod)", "c3", "Canvas architecture"),
  ];

  it("puts the nodes of this canvas first, each group in the daemon's order", () => {
    const groups = sendGroups(targets, "c1", "");
    expect(groups.here.map((t) => t.name)).toEqual(["Sign-up agent", "Infra agent"]);
    expect(groups.others.map((t) => t.name)).toEqual(["DB migration", "Reviewer", "Infra (prod)"]);
    expect(inOrder(groups).map((t) => t.id)).toEqual(["n2", "n3", "n1", "n4", "n5"]);
  });

  it("filters by name, whatever the case and the accents", () => {
    const groups = sendGroups(targets, "c1", "  infra ");
    expect(groups.here.map((t) => t.name)).toEqual(["Infra agent"]);
    expect(groups.others.map((t) => t.name)).toEqual(["Infra (prod)"]);
    expect(inOrder(sendGroups([target("n9", "Équipe", "c1")], "c1", "equi"))).toHaveLength(1);
    expect(inOrder(sendGroups(targets, "c1", "nobody"))).toEqual([]);
  });

  it("does not filter on the canvas's name", () => {
    expect(inOrder(sendGroups(targets, "c1", "cockpit"))).toEqual([]);
  });
});

describe("a selection to send", () => {
  const elements = [
    { id: "r1", type: "rectangle" },
    { id: "t1", type: "text", containerId: "r1" },
    { id: "a1", type: "arrow" },
    { id: "f1", type: "frame" },
    { id: "in-frame", type: "ellipse", frameId: "f1" },
    { id: "gone", type: "text", isDeleted: true },
    { id: "node", type: "embeddable", link: "pdo-canvas-node:n1" },
  ];

  it("may be sent when it holds something else than nodes", () => {
    expect(canSend(elements, { r1: true })).toBe(true);
    expect(canSend(elements, { node: true, a1: true })).toBe(true);
    expect(canSend(elements, { node: true })).toBe(false);
    expect(canSend(elements, { gone: true })).toBe(false);
    expect(canSend(elements, {})).toBe(false);
  });

  it("shows the selected elements, their bound text and what lies in a selected frame", () => {
    expect(selectionToSend(elements, { r1: true, a1: true }).map((e) => e.id)).toEqual(["r1", "t1", "a1"]);
    expect(selectionToSend(elements, { f1: true }).map((e) => e.id)).toEqual(["f1", "in-frame"]);
    expect(selectionToSend(elements, { gone: true, node: true }).map((e) => e.id)).toEqual(["node"]);
  });
});

describe("the words and keys of « Send to node »", () => {
  const key = (over: Partial<KeyboardEvent>) => ({ key: "Enter", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...over });

  it("opens on Ctrl+Shift+Enter, or ⌘⇧Enter", () => {
    expect(isSendShortcut(key({ ctrlKey: true, shiftKey: true }))).toBe(true);
    expect(isSendShortcut(key({ metaKey: true, shiftKey: true }))).toBe(true);
    expect(isSendShortcut(key({ ctrlKey: true }))).toBe(false);
    expect(isSendShortcut(key({ shiftKey: true }))).toBe(false);
    expect(isSendShortcut(key({ ctrlKey: true, shiftKey: true, altKey: true }))).toBe(false);
  });

  it("says what was sent, and that it waits", () => {
    expect(sentText("Sign-up agent")).toBe("Image dropped into Sign-up agent's prompt, not submitted.");
    expect(selectionText(3)).toMatch(/^A PNG of 3 selected elements\. It lands in the agent's prompt/);
    expect(selectionText(1)).toMatch(/^A PNG of 1 selected element\./);
  });
});

describe("« Go to node »", () => {
  it("is taken once, by the board of the node's canvas", () => {
    let told = 0;
    const stop = onNodeFocus(() => told++);
    requestNodeFocus("c2", "n7");
    expect(told).toBe(1);
    expect(takeNodeFocus("c1")).toBeNull();
    expect(takeNodeFocus("c2")).toBe("n7");
    expect(takeNodeFocus("c2")).toBeNull();
    stop();
    requestNodeFocus("c2", "n8");
    expect(told).toBe(1);
    takeNodeFocus("c2");
  });
});
