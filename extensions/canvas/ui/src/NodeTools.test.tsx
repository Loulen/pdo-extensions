// The tool of the nodes in Excalidraw's bar: the Agent, and no other, after
// the eraser, put back when Excalidraw rebuilds its bar.
import { expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import NodeTools, { useToolbarSlot } from "./NodeTools";

const BAR = `<label><input data-testid="toolbar-eraser" type="radio"></label><div class="App-toolbar__divider"></div>`;

function Board({ onPick }: { onPick: () => void }) {
  const [root, setRoot] = useState<HTMLDivElement | null>(null);
  const slot = useToolbarSlot(root);
  return (
    <div ref={setRoot}>
      <div data-testid="bar" ref={(bar) => void (bar && !bar.firstChild && (bar.innerHTML = BAR))} />
      <NodeTools slot={slot} placing={false} onPick={onPick} />
    </div>
  );
}

it("poses an Agent, and offers nothing else", async () => {
  const onPick = vi.fn();
  render(<Board onPick={onPick} />);
  const tools = await screen.findByTestId("node-tools");
  expect(within(tools).getAllByRole("radio").map((tool) => tool.getAttribute("aria-label"))).toEqual(["Agent node"]);
  await userEvent.setup().click(screen.getByRole("radio", { name: "Agent node" }));
  expect(onPick).toHaveBeenCalledTimes(1);

  screen.getByTestId("bar").innerHTML = BAR;
  await waitFor(() => expect(screen.getByTestId("node-tools")).toBeInTheDocument());
  expect(screen.getByTestId("node-tools").previousElementSibling).toBe(screen.getByTestId("toolbar-eraser").closest("label"));
});
