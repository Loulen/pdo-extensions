// « Send to node… » once asked (CAN-8): the list of the running Agent nodes
// (this Canvas first, filtered by name, ↑↓ Enter, Escape), the image of the
// selection sent to the one chosen, the toast and its « Go to node », a
// refusal said in the list with nothing sent.
import { beforeAll, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { SendTarget } from "./api";
import SendToNode from "./SendToNode";
import { FakeApi } from "./test/fakeApi";
import { toasts } from "./test/extensionUi";

beforeAll(() => {
  // jsdom makes no object URL.
  URL.createObjectURL = vi.fn(() => "blob:selection");
  URL.revokeObjectURL = vi.fn();
});

const PNG = new Blob([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], { type: "image/png" });

/** Three Canvases: two running agents on « Agent cockpit », others elsewhere. */
function world() {
  const api = new FakeApi();
  const cockpit = api.add("Agent cockpit");
  const revamp = api.add("Sign-up revamp");
  const archi = api.add("Canvas architecture");
  const running = { state: "running" as const };
  api.addNode(revamp.id, { name: "DB migration", ...running });
  api.addNode(cockpit.id, { name: "Sign-up agent", ...running });
  api.addNode(cockpit.id, { name: "Infra agent", state: "awaiting_user" });
  api.addNode(cockpit.id, { name: "Not started" });
  api.addNode(archi.id, { name: "Reviewer", ...running });
  return { api, cockpit, revamp, archi };
}

function open(api: FakeApi, canvasId: string) {
  const onGoTo = vi.fn<(target: SendTarget) => void>();
  const onClose = vi.fn();
  render(
    <SendToNode
      api={api}
      canvasId={canvasId}
      selection={{ count: 3, image: Promise.resolve(PNG) }}
      onGoTo={onGoTo}
      onClose={onClose}
    />,
  );
  return { onGoTo, onClose };
}

const names = (group: string) =>
  within(screen.getByRole("group", { name: group }))
    .getAllByTestId("send-target")
    .map((row) => row.textContent);

describe("« Send to node… »", () => {
  it("lists the running agents, this canvas first, with a preview of the selection", async () => {
    const { api, cockpit } = world();
    open(api, cockpit.id);
    await screen.findByRole("group", { name: "This canvas" });
    expect(names("This canvas")).toEqual(["Sign-up agentRunningAgent cockpit", "Infra agentAwaiting youAgent cockpit"]);
    expect(names("Other canvases")).toEqual(["DB migrationRunningSign-up revamp", "ReviewerRunningCanvas architecture"]);
    expect(await screen.findByTestId("send-preview")).toHaveAttribute("src", "blob:selection");
    expect(screen.getByText(/^A PNG of 3 selected elements/)).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Filter agent nodes by name" })).toHaveFocus();
  });

  it("filters by name, and sends to the one chosen with ↑↓ and Enter", async () => {
    const { api, cockpit } = world();
    const { onClose } = open(api, cockpit.id);
    await screen.findByTestId("send-preview");
    const user = userEvent.setup();
    await user.type(screen.getByRole("combobox"), "a");
    expect(screen.getAllByTestId("send-target").map((r) => r.firstElementChild?.nextSibling?.textContent)).toEqual([
      "Sign-up agent",
      "Infra agent",
      "DB migration",
    ]);
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{ArrowUp}");
    expect(screen.getAllByTestId("send-target")[2]).toHaveAttribute("aria-selected", "true");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(api.sent).toHaveLength(1));
    expect(api.sent[0].node).toBe([...api.nodeStore.values()].find((n) => n.name === "DB migration")?.id);
    expect(api.sent[0].name).toBe("selection");
    expect(api.sent[0].image).toBe(PNG);
    expect(onClose).toHaveBeenCalled();
    expect(toasts.at(-1)).toMatchObject({
      text: "Image dropped into DB migration's prompt, not submitted.",
      actionLabel: "Go to node",
    });
  });

  it("offers « Go to node » once sent", async () => {
    const { api, cockpit } = world();
    const { onGoTo } = open(api, cockpit.id);
    await screen.findByTestId("send-preview");
    await userEvent.setup().click(screen.getByRole("option", { name: /Reviewer/ }));
    await waitFor(() => expect(toasts).toHaveLength(1));
    toasts[0].onAction?.();
    expect(onGoTo).toHaveBeenCalledWith(expect.objectContaining({ name: "Reviewer", canvas_name: "Canvas architecture" }));
  });

  it("says a refusal in the list, sends nothing and stays open", async () => {
    const { api, cockpit } = world();
    api.refuseSend = "missing right in prj-1";
    const { onClose } = open(api, cockpit.id);
    await screen.findByTestId("send-preview");
    await userEvent.setup().keyboard("{Enter}");
    expect(await screen.findByTestId("send-refusal")).toHaveTextContent("Not sent: missing right in prj-1");
    expect(api.sent).toEqual([]);
    expect(onClose).not.toHaveBeenCalled();
    expect(toasts).toEqual([]);
  });

  it("closes on Escape, and says when no agent runs or none matches", async () => {
    const api = new FakeApi();
    const canvas = api.add("Empty");
    const { onClose } = open(api, canvas.id);
    expect(await screen.findByTestId("send-empty")).toHaveTextContent("No running agent node");
    await userEvent.setup().keyboard("{Escape}");
    expect(onClose).toHaveBeenCalled();

    const { api: full, cockpit } = world();
    open(full, cockpit.id);
    await screen.findAllByTestId("send-target");
    await userEvent.setup().type(screen.getAllByRole("combobox").at(-1)!, "zzz");
    expect(screen.getAllByTestId("send-empty").at(-1)).toHaveTextContent("No running agent named like “zzz”");
  });
});
