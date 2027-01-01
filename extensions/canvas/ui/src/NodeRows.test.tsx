// The confirmation of a deletion that ends sessions (CAN-6, design of CAN-1,
// decision 10): each node, its state and how long it has run since it was last
// launched; what an undo gives back.
import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ConfirmDeleteNodes } from "./NodeRows";
import { FakeApi } from "./test/fakeApi";
import { journals } from "./test/extensionUi";

describe("deleting a node that holds a session", () => {
  it("asks first, listing the node, its state and how long it has run", async () => {
    vi.useFakeTimers({ now: new Date("2026-10-29T10:48:00.000Z"), toFake: ["Date"] });
    const api = new FakeApi();
    const node = api.addNode("c1", { name: "Infra agent" });
    const started = await api.startNode(node.id, {});
    api.nodeStore.set(node.id, { ...started, state: "awaiting_user" });
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    render(
      <ConfirmDeleteNodes
        asked={[{ element: "e1", node: node.id }]}
        nodes={api.nodeStore}
        onConfirm={onConfirm}
        onClose={onClose}
      />,
    );
    vi.useRealTimers();
    const dialog = screen.getByRole("dialog", { name: "Terminate and delete this node?" });
    const row = within(dialog).getByTestId("node-row");
    expect(row).toHaveTextContent("Infra agent");
    expect(row).toHaveTextContent("awaiting you · 48 min");
    expect(dialog).toHaveTextContent(
      "Its session ends now and its conversation is forgotten. Ctrl+Z puts the node back, not started, with its configuration and prompt.",
    );
    await userEvent.setup().click(within(dialog).getByRole("button", { name: "Terminate and delete" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("counts how long it has run from its last relaunch", async () => {
    vi.useFakeTimers({ now: new Date("2026-10-29T10:48:00.000Z"), toFake: ["Date"] });
    const api = new FakeApi();
    const node = api.addNode("c1", { name: "Infra agent" });
    const started = await api.startNode(node.id, {});
    api.nodeStore.set(node.id, started);
    journals.set(started.session!.id, [
      { at: "2026-10-29T10:00:00.000Z", kind: "opened" },
      { at: "2026-10-29T10:40:00.000Z", kind: "terminated" },
      { at: "2026-10-29T10:47:00.000Z", kind: "relaunched" },
      { at: "2026-10-29T10:47:01.000Z", kind: "running" },
    ]);
    render(
      <ConfirmDeleteNodes
        asked={[{ element: "e1", node: node.id }]}
        nodes={api.nodeStore}
        onConfirm={() => {}}
        onClose={() => {}}
      />,
    );
    vi.useRealTimers();
    const dialog = screen.getByRole("dialog", { name: "Terminate and delete this node?" });
    expect(within(dialog).getByTestId("node-row")).toHaveTextContent("running · 1 min");
  });

  it("names how many nodes end when several do", () => {
    const api = new FakeApi();
    const a = api.addNode("c1", { name: "A", state: "running" });
    const b = api.addNode("c1", { name: "B", state: "running" });
    render(
      <ConfirmDeleteNodes
        asked={[
          { element: "e1", node: a.id },
          { element: "e2", node: b.id },
          { element: "e3", node: b.id },
        ]}
        nodes={api.nodeStore}
        onConfirm={() => {}}
        onClose={() => {}}
      />,
    );
    const dialog = screen.getByRole("dialog", { name: "Terminate and delete these 2 nodes?" });
    expect(within(dialog).getAllByTestId("node-row")).toHaveLength(2);
    expect(dialog).toHaveTextContent(
      "Their sessions end now and their conversations are forgotten. Ctrl+Z puts them back, not started, with their configuration and prompt.",
    );
  });
});
