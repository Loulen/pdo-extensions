// A Node de canvas as its Element shows it (CAN-5): its form while not
// started (prefilled, focused, Enter starts, a full Cap said in the frame,
// the folder locked, the sentence of its refusal in its tooltip), the core's
// terminal while it lives, its header (state, Terminate, Relaunch, rename;
// refused, greyed with the sentence), its ended screen. Under the
// zoom, its name and state only; off screen, no terminal; in full screen on
// the board, back by Escape out of its terminal (CAN-6).
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import type { CanvasNode, HarnessCatalog, RightName } from "./api";
import NodeCard, { NodesContext, ZOOM_SETTLE_MS, type NodeView } from "./NodeCard";
import NodeFullScreen from "./NodeFullScreen";
import { formToSend } from "./nodes";
import { FakeApi } from "./test/fakeApi";
import { toasts } from "./test/extensionUi";

const catalog: HarnessCatalog = {
  harnesses: [
    { name: "claude", installed: true, models: ["opus", "sonnet"], efforts: ["low", "medium", "high"], hasEffort: true },
    { name: "copilot", installed: true, models: [], efforts: [], hasEffort: false },
  ],
  defaultHarness: "claude",
  defaultModels: { claude: "sonnet" },
};

/** The sentences of the refusals, as an extension of rights says them. */
const REFUSALS: Partial<Record<RightName, string>> = {
  write: "You can't edit canvases in Project P. Ask a Maintainer of P.",
  open_terminal: "You can't open terminals in Project P. Ask a Maintainer of P.",
  choose_folder: "You can't choose a node's folder in Project P. Ask a Maintainer of P.",
};

/** One node's card, its gestures through `api`, as the board gives them. */
function Card({
  api,
  id,
  canWrite = true,
  canOpenTerminal = true,
  canChooseFolder = true,
  posed = false,
  view,
  fullScreen = false,
}: {
  api: FakeApi;
  id: string;
  canWrite?: boolean;
  canOpenTerminal?: boolean;
  canChooseFolder?: boolean;
  posed?: boolean;
  view?: NodeView;
  /** The board's full screen, as the board shows it. */
  fullScreen?: boolean;
}) {
  const [nodes, setNodes] = useState(() => new Map(api.nodeStore));
  const [full, setFull] = useState<string | null>(null);
  const keep = (node: CanvasNode) => {
    setNodes((held) => new Map(held).set(node.id, node));
    return node;
  };
  return (
    <NodesContext.Provider
      value={{
        nodes,
        catalog,
        defaultFolder: "/code/pdo-extensions",
        canWrite,
        canOpenTerminal,
        canChooseFolder,
        refusals: REFUSALS,
        justPosed: new Set(posed ? [id] : []),
        fullScreen: full,
        toggleFullScreen: (nodeId) => setFull((current) => (current === nodeId ? null : nodeId)),
        start: async (nodeId, values) => keep(await api.startNode(nodeId, formToSend(nodes.get(nodeId)!.kind, values))),
        rename: async (nodeId, name) => keep(await api.changeNode(nodeId, { name })),
        terminate: async (nodeId) => keep(await api.terminateNode(nodeId)),
        relaunch: async (nodeId) => keep(await api.relaunchNode(nodeId)),
      }}
    >
      <NodeCard nodeId={id} view={view} />
      {fullScreen && full && <NodeFullScreen nodeId={full} onLeave={() => setFull(null)} />}
    </NodesContext.Provider>
  );
}

describe("a node of the canvas", () => {
  it("is posed with its form prefilled, the focus on its prompt, and Enter starts it", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1", { name: "Agent 4" });
    render(<Card api={api} id={node.id} posed />);
    const header = screen.getByTestId("node-header");
    expect(within(header).getByTestId("node-name")).toHaveTextContent("Agent 4");
    expect(within(header).getByTestId("node-state")).toHaveTextContent("Not started");
    expect(screen.getByTestId("node-card")).toHaveAttribute("data-state", "not_started");
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveValue("Agent 4");
    expect(screen.getByRole("textbox", { name: "Folder" })).toHaveAttribute("placeholder", "/code/pdo-extensions");
    expect(screen.getByRole("button", { name: "Harness" })).toHaveTextContent("claude");
    expect(screen.getByRole("button", { name: "Model" })).toHaveTextContent("Default");
    expect(screen.getByRole("radio", { name: "Default" })).toHaveAttribute("aria-checked", "true");
    const prompt = screen.getByRole("textbox", { name: "Initial prompt" });
    await waitFor(() => expect(prompt).toHaveFocus());

    const user = userEvent.setup();
    await user.click(screen.getByRole("radio", { name: "high" }));
    await user.click(prompt);
    await user.type(prompt, "Check the drift{Shift>}{Enter}{/Shift}then fix it");
    expect(api.calls).toEqual([]);
    await user.type(prompt, "{Enter}");
    await waitFor(() => expect(api.calls).toHaveLength(1));
    expect(api.calls[0]).toBe(
      `startNode ${node.id} ${JSON.stringify({
        name: "Agent 4",
        folder: null,
        harness: null,
        model: null,
        effort: "high",
        prompt: "Check the drift\nthen fix it",
      })}`,
    );
    // Started: the core's terminal of its session takes the frame.
    const terminal = await screen.findByTestId("session-terminal");
    expect(terminal).toHaveAttribute("data-session", `pdo-hosted-${node.id}`);
    expect(screen.getByTestId("node-state")).toHaveTextContent("Running");
    expect(screen.queryByTestId("node-form")).not.toBeInTheDocument();
  });

  it("says a full Cap in its frame and stays not started", async () => {
    const api = new FakeApi();
    api.capFull = true;
    const node = api.addNode("c1");
    render(<Card api={api} id={node.id} />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByTestId("node-error")).toHaveTextContent(
      "Session cap reached (20 / 20). Terminate a session, or raise the cap in Settings.",
    );
    expect(screen.getByTestId("node-form")).toBeInTheDocument();
    expect(screen.getByTestId("node-state")).toHaveTextContent("Not started");
  });

  it("locks the folder for who may not choose it", () => {
    const api = new FakeApi();
    const node = api.addNode("c1");
    render(<Card api={api} id={node.id} canChooseFolder={false} />);
    expect(screen.queryByRole("textbox", { name: "Folder" })).not.toBeInTheDocument();
    expect(screen.getByTestId("node-folder-locked")).toHaveTextContent("/code/pdo-extensions");
    fireEvent.mouseEnter(screen.getByTestId("node-folder-locked"));
    expect(screen.getByRole("tooltip")).toHaveTextContent(REFUSALS.choose_folder!);
  });

  it("starts a Terminal on its name and folder alone", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1", { kind: "terminal", name: "Terminal 1" });
    render(<Card api={api} id={node.id} />);
    expect(screen.queryByRole("textbox", { name: "Initial prompt" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Harness" })).not.toBeInTheDocument();
    const user = userEvent.setup();
    await user.type(screen.getByRole("textbox", { name: "Folder" }), "/srv/app{Enter}");
    await waitFor(() =>
      expect(api.calls).toEqual([`startNode ${node.id} ${JSON.stringify({ name: "Terminal 1", folder: "/srv/app" })}`]),
    );
  });

  it("shows its state in its header and frame, Terminate while it lives, Relaunch once ended", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1", { name: "Infra", config: { harness: null, model: "opus", effort: null, prompt: null } });
    await api.startNode(node.id, {});
    api.nodeStore.set(node.id, {
      ...api.nodeStore.get(node.id)!,
      state: "awaiting_user",
    });
    render(<Card api={api} id={node.id} />);
    expect(screen.getByTestId("node-card")).toHaveAttribute("data-state", "awaiting_user");
    expect(screen.getByTestId("node-state")).toHaveTextContent("Awaiting you");
    expect(screen.getByTestId("node-header")).toHaveTextContent("claude · opus");

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Terminate" }));
    expect(await screen.findByTestId("node-ended")).toHaveTextContent(
      "Relaunch resumes the conversation when the harness can.",
    );
    expect(screen.getByTestId("node-state")).toHaveTextContent("Ended");
    expect(screen.queryByTestId("session-terminal")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Terminate" })).not.toBeInTheDocument();

    // A full Cap refuses the relaunch: a toast says so.
    api.capFull = true;
    await user.click(screen.getByRole("button", { name: "Relaunch" }));
    await waitFor(() => expect(toasts.at(-1)?.kind).toBe("error"));
    expect(toasts.at(-1)?.text).toMatch(/^Session cap reached/);
    api.capFull = false;
    expect(screen.getByRole("button", { name: "Relaunch" })).toHaveAttribute("data-tone", "primary");
    await user.click(screen.getByRole("button", { name: "Relaunch" }));
    expect(await screen.findByTestId("session-terminal")).toBeInTheDocument();
    expect(api.calls.slice(-3)).toEqual([`terminateNode ${node.id}`, `relaunchNode ${node.id}`, `relaunchNode ${node.id}`]);
  });

  it("is renamed by a double-click on its name", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1", { name: "Agent 1" });
    render(<Card api={api} id={node.id} />);
    const user = userEvent.setup();
    await user.dblClick(screen.getByTestId("node-name"));
    const field = screen.getByRole("textbox", { name: "Node name" });
    await user.clear(field);
    await user.type(field, "Infra{Enter}");
    await waitFor(() => expect(screen.getByTestId("node-name")).toHaveTextContent("Infra"));
    expect(api.calls).toEqual([`changeNode ${node.id} ${JSON.stringify({ name: "Infra" })}`]);
  });

  it("leaves a reader to watch: no form, Terminate greyed with its sentence, the terminal as spectator", async () => {
    const api = new FakeApi();
    const posed = api.addNode("c1");
    const running = api.addNode("c1");
    await api.startNode(running.id, {});
    render(
      <>
        <Card api={api} id={posed.id} canWrite={false} />
        <Card api={api} id={running.id} canWrite={false} />
      </>,
    );
    expect(screen.queryByTestId("node-form")).not.toBeInTheDocument();
    expect(screen.getByText("Not started yet")).toBeInTheDocument();
    expect(screen.getByTestId("session-terminal")).toHaveAttribute("data-session", `pdo-hosted-${running.id}`);
    const terminate = screen.getByRole("button", { name: "Terminate" });
    expect(terminate).toHaveAttribute("aria-disabled", "true");
    const user = userEvent.setup();
    await user.click(terminate);
    expect(api.calls.filter((c) => c.startsWith("terminateNode"))).toEqual([]);
    await user.hover(terminate);
    expect(screen.getByRole("tooltip")).toHaveTextContent(REFUSALS.write!);
    await user.dblClick(screen.getAllByTestId("node-name")[0]);
    expect(screen.queryByRole("textbox", { name: "Node name" })).not.toBeInTheDocument();
  });

  it("says when its node is unknown to the canvas", () => {
    render(<Card api={new FakeApi()} id="nope" />);
    expect(screen.getByTestId("node-missing")).toHaveTextContent("This node is not on this canvas");
  });

  it("leaves a Developer neither start, drive nor rename a Terminal, nor a node in a chosen folder", async () => {
    const api = new FakeApi();
    const posed = api.addNode("c1", { kind: "terminal", name: "Terminal 1" });
    const shell = api.addNode("c1", { kind: "terminal", name: "Terminal 2" });
    await api.startNode(shell.id, {});
    const elsewhere = api.addNode("c1", { name: "Ops", folder: "/srv" });
    await api.startNode(elsewhere.id, {});
    await api.terminateNode(elsewhere.id);
    render(
      <>
        <Card api={api} id={posed.id} canOpenTerminal={false} canChooseFolder={false} />
        <Card api={api} id={shell.id} canOpenTerminal={false} canChooseFolder={false} />
        <Card api={api} id={elsewhere.id} canOpenTerminal={false} canChooseFolder={false} />
      </>,
    );
    expect(screen.queryByTestId("node-form")).not.toBeInTheDocument();
    expect(screen.queryByTestId("session-terminal")).not.toBeInTheDocument();
    expect(screen.getByTestId("node-reserved")).toHaveTextContent(REFUSALS.open_terminal!);
    expect(screen.getByTestId("node-refusal")).toHaveTextContent(REFUSALS.open_terminal!);
    // Terminate and Relaunch are greyed, with why: the daemon refuses both
    // to who may not open the node.
    const terminate = screen.getByRole("button", { name: "Terminate" });
    expect(terminate).toHaveAttribute("aria-disabled", "true");
    fireEvent.mouseEnter(terminate);
    expect(screen.getByRole("tooltip")).toHaveTextContent(REFUSALS.open_terminal!);
    fireEvent.mouseLeave(terminate);
    const relaunch = screen.getByRole("button", { name: "Relaunch" });
    expect(relaunch).toHaveAttribute("aria-disabled", "true");
    // Greyed, it is no longer the view's main action: not drawn as one.
    expect(relaunch).toHaveAttribute("data-tone", "default");
    fireEvent.mouseEnter(relaunch);
    expect(screen.getByRole("tooltip")).toHaveTextContent(REFUSALS.choose_folder!);
    fireEvent.mouseLeave(relaunch);
    // Their names are not theirs to change either.
    for (const name of screen.getAllByTestId("node-name")) fireEvent.doubleClick(name);
    expect(screen.queryByRole("textbox", { name: "Node name" })).not.toBeInTheDocument();
    // Nothing names a Role.
    expect(document.body).not.toHaveTextContent(/Maintainers and Administrators|Reader|Developer/);
  });

  it("shows its name and state only under the zoom where it is read, at a size read at any zoom", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1", { name: "Infra agent" });
    await api.startNode(node.id, {});
    const { rerender } = render(<Card api={api} id={node.id} view={{ zoom: 0.25, compact: true, onScreen: true }} />);
    const compact = screen.getByTestId("node-compact");
    expect(compact).toHaveTextContent("Infra agent");
    expect(compact.style.transform).toBe("scale(4)");
    expect(screen.getByTestId("node-state")).toHaveTextContent("Running");
    expect(screen.queryByTestId("node-header")).not.toBeInTheDocument();
    expect(screen.queryByTestId("session-terminal")).not.toBeInTheDocument();
    // Zoomed in again: its terminal is back.
    rerender(<Card api={api} id={node.id} view={{ zoom: 0.8, compact: false, onScreen: true }} />);
    expect(screen.getByTestId("session-terminal")).toBeInTheDocument();
    expect(screen.queryByTestId("node-compact")).not.toBeInTheDocument();
  });

  // ACD-413: xterm maps the pointer to a row from its visual rect and its unscaled
  // cells. Excalidraw scales the node by its zoom: the terminal cancels that scale
  // and carries the zoom in its font instead, so a drag selects the row under the pointer.
  it("cancels the canvas zoom around its terminal and carries it in the terminal's font", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1");
    await api.startNode(node.id, {});
    for (const zoom of [0.7, 1.5]) {
      const { unmount } = render(<Card api={api} id={node.id} view={{ zoom, compact: false, onScreen: true }} />);
      expect(screen.getByTestId("session-terminal")).toHaveAttribute("data-zoom", String(zoom));
      const frame = screen.getByTestId("node-terminal-frame");
      expect(frame.style.transform).toBe(`scale(${1 / zoom})`);
      expect(frame.style.transformOrigin).toBe("0 0");
      expect(frame.style.width).toBe(`${zoom * 100}%`);
      expect(frame.style.height).toBe(`${zoom * 100}%`);
      unmount();
    }
  });

  it("takes a new canvas zoom in its terminal's font once the zoom settles, not at each step", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1");
    await api.startNode(node.id, {});
    const { rerender } = render(<Card api={api} id={node.id} view={{ zoom: 1, compact: false, onScreen: true }} />);
    const terminal = screen.getByTestId("session-terminal");
    expect(terminal).toHaveAttribute("data-zoom", "1");
    vi.useFakeTimers();
    try {
      // A wheel gesture: the terminal keeps its font, so its session is not
      // resized at each step; its frame still fills the card.
      for (const zoom of [1.1, 1.25, 1.4]) {
        rerender(<Card api={api} id={node.id} view={{ zoom, compact: false, onScreen: true }} />);
        act(() => vi.advanceTimersByTime(ZOOM_SETTLE_MS - 50));
      }
      expect(screen.getByTestId("session-terminal")).toBe(terminal);
      expect(terminal).toHaveAttribute("data-zoom", "1");
      expect(screen.getByTestId("node-terminal-frame").style.transform).toBe("scale(1)");
      // Settled: the font takes the zoom, the frame cancels it exactly.
      act(() => vi.advanceTimersByTime(50));
      expect(screen.getByTestId("session-terminal")).toHaveAttribute("data-zoom", "1.4");
      const frame = screen.getByTestId("node-terminal-frame");
      expect(frame.style.transform).toBe(`scale(${1 / 1.4})`);
      expect(frame.style.width).toBe("140%");
      expect(frame.style.getPropertyValue("--pdo-node-zoom")).toBe("1.4");
    } finally {
      vi.useRealTimers();
    }
  });

  it("holds no terminal off screen, its session going on", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1");
    await api.startNode(node.id, {});
    const { rerender } = render(<Card api={api} id={node.id} view={{ zoom: 1, compact: false, onScreen: false }} />);
    expect(screen.queryByTestId("session-terminal")).not.toBeInTheDocument();
    expect(screen.getByTestId("node-off-screen")).toBeInTheDocument();
    expect(screen.getByTestId("node-state")).toHaveTextContent("Running");
    rerender(<Card api={api} id={node.id} view={{ zoom: 1, compact: false, onScreen: true }} />);
    expect(screen.getByTestId("session-terminal")).toBeInTheDocument();
    expect(api.calls).toEqual([`startNode ${node.id} {}`]);
  });

  it("goes full screen from its header and back by the same button or Escape, its session the same", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1", { name: "Sign-up agent" });
    await api.startNode(node.id, {});
    render(<Card api={api} id={node.id} fullScreen />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Full screen" }));

    // One terminal, of the same session, in full screen; the Element says where it is.
    const view = screen.getByTestId("node-full-screen-view");
    expect(within(view).getByTestId("session-terminal")).toHaveAttribute("data-session", `pdo-hosted-${node.id}`);
    expect(screen.getAllByTestId("session-terminal")).toHaveLength(1);
    // Not under Excalidraw's scale: no zoom imposed on its terminal.
    expect(within(view).getByTestId("session-terminal")).toHaveAttribute("data-zoom", "1");
    expect(screen.getByTestId("node-in-full-screen")).toHaveTextContent("Open in full screen");
    expect(within(view).getByTestId("node-full-screen-hint")).toHaveTextContent(
      "Escback to the canvas · the session keeps running",
    );
    expect(within(view).getByTestId("node-header")).toHaveClass("h-9");

    // Escape from the terminal is its own (an agent's, vim's).
    const xterm = document.createElement("textarea");
    xterm.className = "xterm-helper-textarea";
    const holder = document.createElement("div");
    holder.className = "xterm";
    holder.appendChild(xterm);
    within(view).getByTestId("node-terminal").appendChild(holder);
    fireEvent.keyDown(xterm, { key: "Escape" });
    expect(screen.getByTestId("node-full-screen-view")).toBeInTheDocument();

    // Elsewhere, it brings the node back; nothing was asked of the daemon.
    const seenAfter = vi.fn();
    document.addEventListener("keydown", seenAfter);
    fireEvent.keyDown(document.body, { key: "Escape" });
    document.removeEventListener("keydown", seenAfter);
    expect(seenAfter).not.toHaveBeenCalled();
    expect(screen.queryByTestId("node-full-screen-view")).not.toBeInTheDocument();
    expect(screen.getByTestId("session-terminal")).toHaveAttribute("data-session", `pdo-hosted-${node.id}`);

    // The same button, twice.
    await user.click(screen.getByRole("button", { name: "Full screen" }));
    await user.click(within(screen.getByTestId("node-full-screen-view")).getByRole("button", { name: "Back to the canvas" }));
    expect(screen.queryByTestId("node-full-screen-view")).not.toBeInTheDocument();
    expect(api.calls).toEqual([`startNode ${node.id} {}`]);
  });

  it("leaves Escape to a dialog over the full screen, not to the page's shell around it", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1");
    await api.startNode(node.id, {});
    // The core's shell is a dialog holding the page.
    render(
      <div role="dialog" aria-label="Canvas">
        <Card api={api} id={node.id} fullScreen />
      </div>,
    );
    await userEvent.setup().click(screen.getByRole("button", { name: "Full screen" }));
    const over = document.createElement("div");
    over.setAttribute("role", "dialog");
    over.getBoundingClientRect = () => DOMRect.fromRect({ width: 320, height: 200 });
    document.body.appendChild(over);
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.getByTestId("node-full-screen-view")).toBeInTheDocument();
    over.remove();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByTestId("node-full-screen-view")).not.toBeInTheDocument();
  });

  it("leaves the full screen by Escape while Excalidraw keeps the pickers of a selected Element", async () => {
    const api = new FakeApi();
    const node = api.addNode("c1");
    await api.startNode(node.id, {});
    render(<Card api={api} id={node.id} fullScreen />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Full screen" }));
    const view = screen.getByTestId("node-full-screen-view");
    // What its properties panel leaves in the page: `role="dialog"`, zero
    // wide, or shown under the full screen.
    const picker = (rect: DOMRect) => {
      const layer = document.createElement("div");
      layer.className = "color-picker-container";
      layer.setAttribute("role", "dialog");
      layer.getBoundingClientRect = () => rect;
      document.body.appendChild(layer);
      return layer;
    };
    const hidden = picker(DOMRect.fromRect({ width: 0, height: 40 }));
    const under = picker(DOMRect.fromRect({ x: 10, y: 10, width: 180, height: 40 }));
    document.elementFromPoint = () => view;
    try {
      fireEvent.keyDown(document.body, { key: "Escape" });
    } finally {
      hidden.remove();
      under.remove();
      delete (document as Partial<Document>).elementFromPoint;
    }
    expect(screen.queryByTestId("node-full-screen-view")).not.toBeInTheDocument();
  });

  it("offers no full screen without a terminal to show", () => {
    const api = new FakeApi();
    const node = api.addNode("c1");
    render(<Card api={api} id={node.id} />);
    expect(screen.queryByRole("button", { name: "Full screen" })).not.toBeInTheDocument();
  });
});
