// The detail of a Node de canvas in its drawer (CAN-7, design of CAN-1,
// decision 8): the core's bricks of its session, composed and handed what the
// canvas adds (its name, « on <Canvas> », Go to node, Full screen, close);
// opened and closed by Details in the node's header, following the node live.
import { describe, expect, it, vi } from "vitest";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import type { CanvasNode } from "./api";
import NodeCard from "./NodeCard";
import NodeDrawer, { popupOpen } from "./NodeDrawer";
import { FakeApi } from "./test/fakeApi";
import NodeBoard from "./test/nodeBoard";

/** The board as far as the drawer goes: its nodes, the node detailed. */
function Board({
  api,
  initial = null,
  cards = [],
  onGoTo = () => {},
  onFullScreen,
  expose,
}: {
  api: FakeApi;
  initial?: string | null;
  cards?: string[];
  onGoTo?: (id: string) => void;
  onFullScreen?: (id: string) => void;
  expose?: (set: (node: CanvasNode) => void) => void;
}) {
  const [details, setDetails] = useState<string | null>(initial);
  return (
    <NodeBoard api={api} details={details} showDetails={setDetails} expose={expose}>
      {cards.map((id) => (
        <NodeCard key={id} nodeId={id} />
      ))}
      {details && (
        <NodeDrawer
          nodeId={details}
          canvasName="Cockpit"
          onClose={() => setDetails(null)}
          onGoTo={onGoTo}
          onFullScreen={onFullScreen}
        />
      )}
    </NodeBoard>
  );
}

async function running(api: FakeApi, extra: Partial<CanvasNode> = {}): Promise<CanvasNode> {
  const node = api.addNode("c1", { name: "Infra", ...extra });
  return api.startNode(node.id, {});
}

describe("the detail of a node", () => {
  it("composes the core's bricks of its session, Details in the order of the design", async () => {
    const api = new FakeApi();
    const node = await running(api);
    const session = node.session!.id;
    const goTo = vi.fn();
    const full = vi.fn();
    render(<Board api={api} initial={node.id} onGoTo={goTo} onFullScreen={full} />);

    const drawer = screen.getByTestId("node-drawer");
    expect(drawer).toHaveAttribute("data-node", node.id);
    for (const brick of ["header", "actions", "tabs", "waiting", "live", "zoom", "info", "config"]) {
      expect(within(drawer).getByTestId(`brick-${brick}`)).toHaveAttribute("data-session", session);
    }
    expect(within(drawer).getByTestId("brick-header-name")).toHaveTextContent("Infra");
    expect(within(drawer).getByTestId("brick-header-context")).toHaveTextContent("on Cockpit");
    // Details: the waiting banner, the Artefacts live, the Zoom du terminal,
    // the session, its configuration.
    const details = within(within(drawer).getByTestId("brick-tabs")).getAllByTestId(/^brick-/);
    expect(details.map((b) => b.dataset.testid)).toEqual([
      "brick-waiting",
      "brick-live",
      "brick-zoom",
      "brick-info",
      "brick-config",
    ]);

    // The canvas's gestures, before the core's.
    const user = userEvent.setup();
    const actions = within(drawer).getByTestId("brick-actions");
    await user.click(within(actions).getByRole("button", { name: "Go to node" }));
    expect(goTo).toHaveBeenCalledWith(node.id);
    await user.click(within(actions).getByRole("button", { name: "Full screen" }));
    expect(full).toHaveBeenCalledWith(node.id);
  });

  it("has no Full screen until the board offers one", async () => {
    const api = new FakeApi();
    const node = await running(api);
    render(<Board api={api} initial={node.id} />);
    expect(screen.getByRole("button", { name: "Go to node" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Full screen" })).not.toBeInTheDocument();
  });

  it("opens and closes by Details in the node's header, and closes by its ✕ or Escape", async () => {
    const api = new FakeApi();
    const node = await running(api);
    const posed = api.addNode("c1", { name: "Later" });
    render(<Board api={api} cards={[node.id, posed.id]} />);
    // A node not started has no session to detail.
    const [started, notStarted] = screen.getAllByTestId("node-header");
    expect(within(notStarted).queryByRole("button", { name: "Details" })).not.toBeInTheDocument();

    const user = userEvent.setup();
    const button = within(started).getByRole("button", { name: "Details" });
    expect(button).toHaveAttribute("aria-pressed", "false");
    await user.click(button);
    expect(screen.getByTestId("node-drawer")).toHaveAttribute("data-node", node.id);
    expect(button).toHaveAttribute("aria-pressed", "true");
    await user.click(button);
    expect(screen.queryByTestId("node-drawer")).not.toBeInTheDocument();

    await user.click(button);
    await user.click(screen.getByRole("button", { name: "Close details" }));
    expect(screen.queryByTestId("node-drawer")).not.toBeInTheDocument();

    // Escape: the drawer's when it has the focus, Excalidraw's when it has it.
    await user.click(button);
    const excalidraw = document.createElement("div");
    excalidraw.className = "excalidraw";
    excalidraw.tabIndex = 0;
    document.body.append(excalidraw);
    excalidraw.focus();
    await user.keyboard("{Escape}");
    expect(screen.getByTestId("node-drawer")).toBeInTheDocument();
    await user.click(screen.getByTestId("brick-header"));
    await user.keyboard("{Escape}");
    expect(screen.queryByTestId("node-drawer")).not.toBeInTheDocument();
    excalidraw.remove();
  });

  it("leaves Escape to a popup on screen, not to Excalidraw's empty dialogs", async () => {
    const api = new FakeApi();
    const node = await running(api);
    render(<Board api={api} initial={node.id} />);
    // Excalidraw's colour pickers, kept 0 px wide while an element is selected.
    const hidden = document.createElement("div");
    hidden.setAttribute("role", "dialog");
    document.body.append(hidden);
    expect(popupOpen()).toBe(false);
    const menu = document.createElement("div");
    menu.setAttribute("role", "menu");
    menu.getBoundingClientRect = () => ({ width: 120, height: 80 }) as DOMRect;
    document.body.append(menu);
    expect(popupOpen()).toBe(true);

    const user = userEvent.setup();
    await user.click(screen.getByTestId("brick-header"));
    await user.keyboard("{Escape}");
    expect(screen.getByTestId("node-drawer")).toBeInTheDocument();
    menu.remove();
    await user.keyboard("{Escape}");
    expect(screen.queryByTestId("node-drawer")).not.toBeInTheDocument();
    hidden.remove();
  });

  it("follows its node live: renamed, ended, relaunched", async () => {
    const api = new FakeApi();
    const node = await running(api);
    let set: (node: CanvasNode) => void = () => {};
    render(<Board api={api} initial={node.id} expose={(s) => (set = s)} />);
    act(() => set({ ...node, name: "Infra 2" }));
    expect(screen.getByTestId("brick-header-name")).toHaveTextContent("Infra 2");
    const ended = await api.terminateNode(node.id);
    act(() => set(ended));
    expect(screen.getByTestId("node-drawer")).toHaveAttribute("data-state", "ended");
    expect(screen.getByTestId("brick-header")).toHaveAttribute("data-session", node.session!.id);
  });

  it("closes once its node has no session to show", async () => {
    const api = new FakeApi();
    const node = await running(api);
    let set: (node: CanvasNode) => void = () => {};
    render(<Board api={api} initial={node.id} expose={(s) => (set = s)} />);
    act(() => set({ ...node, state: "not_started", session: null }));
    expect(screen.queryByTestId("node-drawer")).not.toBeInTheDocument();
  });
});
