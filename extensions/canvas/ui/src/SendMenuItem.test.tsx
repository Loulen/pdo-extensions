// « Send to node… » in Excalidraw's context menu (CAN-8): put at its top when
// the selection may be sent, with its shortcut, put back each time the menu
// opens; the menu raised when the entry pushes it past the board.
import { describe, expect, it, vi } from "vitest";
import { act, render, waitFor } from "@testing-library/react";
import { useState } from "react";
import SendMenuItem, { refit, useContextMenuSlot } from "./SendMenuItem";

/** A board whose context menu opens and closes as Excalidraw's does. */
function setup(wanted: () => boolean) {
  const onSend = vi.fn();
  function Harness() {
    const [root, setRoot] = useState<HTMLDivElement | null>(null);
    const slot = useContextMenuSlot(root, wanted);
    return (
      <div ref={setRoot} data-testid="root">
        <SendMenuItem slot={slot} onSend={onSend} />
      </div>
    );
  }
  const { getByTestId } = render(<Harness />);
  const root = getByTestId("root");
  const board = document.createElement("div");
  board.className = "excalidraw";
  root.append(board);
  const open = () => {
    const popover = document.createElement("div");
    popover.className = "popover";
    popover.style.top = "500px";
    const menu = document.createElement("ul");
    menu.className = "context-menu";
    menu.innerHTML = `<li data-testid="cut"><button class="context-menu-item">Cut</button></li>`;
    popover.append(menu);
    board.append(popover);
    return menu;
  };
  const close = () => board.replaceChildren();
  return { onSend, open, close };
}

describe("« Send to node… » in the context menu", () => {
  it("is the first entry, then a separator, and sends on a click", async () => {
    const { onSend, open } = setup(() => true);
    const menu = open();
    await waitFor(() => expect(menu.firstElementChild).toHaveAttribute("data-testid", "send-to-node"));
    // Its text is drawn just after its place is made.
    await waitFor(() => expect(menu.firstElementChild).toHaveTextContent("Send to node…Ctrl+Shift+Enter"));
    expect(menu.children[1].tagName).toBe("HR");
    expect(menu.children[2]).toHaveAttribute("data-testid", "cut");
    act(() => (menu.querySelector(".pdo-send-to-node button") as HTMLButtonElement).click());
    expect(onSend).toHaveBeenCalledTimes(1);
  });

  it("is put back each time the menu opens, and absent when the selection holds only nodes", async () => {
    let sendable = true;
    const { open, close } = setup(() => sendable);
    const first = open();
    await waitFor(() => expect(first.firstElementChild).toHaveAttribute("data-testid", "send-to-node"));
    act(() => close());
    const again = open();
    await waitFor(() => expect(again.firstElementChild).toHaveAttribute("data-testid", "send-to-node"));
    await waitFor(() => expect(again.firstElementChild).toHaveTextContent("Send to node…"));
    act(() => close());
    sendable = false;
    const nodesOnly = open();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(nodesOnly.firstElementChild).toHaveAttribute("data-testid", "cut");
    expect(nodesOnly.querySelector("hr")).toBeNull();
  });

  it("raises a menu the entry pushed past the board's bottom edge", () => {
    const board = document.createElement("div");
    board.className = "excalidraw";
    const popover = document.createElement("div");
    popover.className = "popover";
    popover.style.top = "500px";
    const slot = document.createElement("li");
    popover.append(slot);
    board.append(popover);
    document.body.append(board);
    board.getBoundingClientRect = () => ({ bottom: 800 }) as DOMRect;
    popover.getBoundingClientRect = () => ({ bottom: 840 }) as DOMRect;
    refit(slot);
    expect(popover.style.top).toBe("460px");
    popover.getBoundingClientRect = () => ({ bottom: 700 }) as DOMRect;
    refit(slot);
    expect(popover.style.top).toBe("460px");
    board.remove();
  });
});
