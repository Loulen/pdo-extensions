import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { Project } from "./api";
import CanvasPage, { type PageShell } from "./CanvasPage";
import { FakeApi } from "./test/fakeApi";
import { copied, toasts } from "./test/extensionUi";
import { registerFlush } from "./flush";

const projects: Project[] = [
  { id: "p-pdo", name: "pdo-extensions", members: ["/code/pdo-extensions"], primary_repo: "/code/pdo-extensions" },
  { id: "p-infra", name: "Infra", members: ["/code/infra"] },
];

function shell() {
  return { setBreadcrumb: vi.fn(), setActions: vi.fn(), close: vi.fn() } satisfies PageShell;
}

/** The page on `api`, its Canvases shown by a stand-in board. */
function open(api: FakeApi, path = "", navigate = vi.fn(), pageShell: PageShell = shell()) {
  render(
    <CanvasPage
      api={api}
      context={{ path }}
      navigate={navigate}
      shell={pageShell}
      board={({ canvas }) => <div data-testid="board">{`board of ${canvas.name}${canvas.rights.write ? "" : " (read only)"}`}</div>}
    />,
  );
  return { navigate, shell: pageShell };
}

const group = (key: string) => screen.getByTestId(`canvas-group-${key}`);

/** The sentences of the refusals, as an extension of rights says them. */
const CANT_EDIT = "You can't edit canvases in Project pdo-extensions. Ask a Maintainer of pdo-extensions.";
const CANT_DELETE = "You can't delete canvases in Project pdo-extensions. Ask a Maintainer of pdo-extensions.";
const CANT_CREATE_OUTSIDE = "You can't edit Canvases. Ask an administrator.";
const CANT_CREATE_IN_INFRA = "You can't create canvases in Project Infra. Ask a Maintainer of Infra.";

describe("the canvas page", () => {
  it("opens on an empty list, with « No project »", async () => {
    open(new FakeApi(projects));
    expect(await screen.findByText("No canvas yet")).toBeInTheDocument();
    expect(within(group("__none__")).getByText("No project")).toBeInTheDocument();
    expect(within(group("__none__")).getByText("No canvas yet.")).toBeInTheDocument();
  });

  it("gives its board the same way to say an error at each render", async () => {
    const api = new FakeApi(projects);
    const { id } = api.add("Agent cockpit", "p-pdo");
    const given = new Set<(message: string) => void>();
    const page = (pageShell: PageShell) => (
      <CanvasPage
        api={api}
        context={{ path: id }}
        navigate={vi.fn()}
        shell={pageShell}
        board={({ onError }) => {
          given.add(onError);
          return <div data-testid="board" />;
        }}
      />
    );
    const { rerender } = render(page(shell()));
    await screen.findByTestId("board");
    rerender(page(shell()));
    expect(given.size).toBe(1);
  });

  it("groups the canvases by project, then « No project »", async () => {
    const api = new FakeApi(projects);
    api.add("Scratchpad");
    api.add("Sign-up revamp", "p-infra");
    api.add("Agent cockpit", "p-pdo");
    open(api);
    await screen.findByText("Agent cockpit");
    const sections = screen.getAllByRole("region").map((s) => s.getAttribute("aria-label"));
    expect(sections).toEqual(["pdo-extensions", "Infra", "No project"]);
    expect(within(group("p-infra")).getByText("Sign-up revamp")).toBeInTheDocument();
    expect(within(group("__none__")).getByText("Scratchpad")).toBeInTheDocument();
  });

  it("creates a canvas in a project chosen among rows that show only its name", async () => {
    const api = new FakeApi(projects);
    const { navigate } = open(api);
    const user = userEvent.setup();
    await user.click(await screen.findByTestId("canvas-sidebar-new"));
    const dialog = screen.getByRole("dialog", { name: "New canvas" });
    expect(within(dialog).queryByText("/code/pdo-extensions")).not.toBeInTheDocument();
    expect(within(dialog).queryByText(/your home/)).not.toBeInTheDocument();
    expect(within(dialog).getAllByRole("radio").map((r) => r.textContent)).toEqual(["pdo-extensions", "Infra", "No project"]);
    expect(within(dialog).getByRole("radio", { name: /No project/ })).toHaveAttribute("aria-checked", "true");
    await user.type(within(dialog).getByLabelText("Name"), "Agent cockpit");
    await user.click(within(dialog).getByRole("radio", { name: /pdo-extensions/ }));
    await user.click(within(dialog).getByRole("button", { name: "Create" }));
    expect(api.calls).toContain("create Agent cockpit p-pdo");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(within(group("p-pdo")).getByText("Agent cockpit")).toBeInTheDocument();
    expect(navigate).toHaveBeenLastCalledWith("c1");
    expect(await screen.findByTestId("board")).toHaveTextContent("board of Agent cockpit");
  });

  it("tells the canvas/project rule in the tooltip of an (i) next to « Project », not under the list", async () => {
    open(new FakeApi(projects));
    const user = userEvent.setup();
    await user.click(await screen.findByTestId("canvas-sidebar-new"));
    const dialog = screen.getByRole("dialog", { name: "New canvas" });
    expect(within(dialog).queryByText(/at most one project/)).not.toBeInTheDocument();
    const info = within(dialog).getByLabelText("About projects");
    fireEvent.mouseEnter(info);
    const tip = screen.getByRole("tooltip");
    expect(tip).toHaveTextContent("at most one project");
    expect(tip).toHaveTextContent("primary repository");
    fireEvent.mouseLeave(info);
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
    fireEvent.focus(info);
    expect(screen.getByRole("tooltip")).toHaveTextContent("at most one project");
  });

  it("creates in a group's project from its « + »", async () => {
    const api = new FakeApi(projects);
    api.add("Sign-up revamp", "p-infra");
    open(api);
    const user = userEvent.setup();
    await screen.findByText("Sign-up revamp");
    await user.click(screen.getByRole("button", { name: "New canvas in Infra" }));
    expect(screen.getByRole("radio", { name: /Infra/ })).toHaveAttribute("aria-checked", "true");
  });

  it("renames, moves to another project and copies the link from a row's menu", async () => {
    const api = new FakeApi(projects);
    const canvas = api.add("Sketch", "p-pdo");
    open(api);
    const user = userEvent.setup();
    await screen.findByText("Sketch");

    await user.click(screen.getByRole("button", { name: "Actions for Sketch" }));
    await user.click(await screen.findByRole("menuitem", { name: "Rename" }));
    const field = screen.getByLabelText("Canvas name");
    await user.clear(field);
    await user.type(field, "Canvas architecture{Enter}");
    expect(api.calls).toContain(`rename ${canvas.id} Canvas architecture`);
    expect(await screen.findByText("Canvas architecture")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Actions for Canvas architecture" }));
    expect(await screen.findByRole("menuitemradio", { name: "pdo-extensions" })).toHaveAttribute("aria-checked", "true");
    await user.click(screen.getByRole("menuitemradio", { name: "No project" }));
    expect(api.calls).toContain(`attach ${canvas.id} null`);
    await waitFor(() => expect(within(group("__none__")).getByText("Canvas architecture")).toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "Actions for Canvas architecture" }));
    await user.click(await screen.findByRole("menuitem", { name: "Copy link" }));
    expect(copied.at(-1)).toBe(`${window.location.origin}/#/ext/canvas/topbar/end/${canvas.id}`);
  });

  it("moves a canvas to the trash, with Undo, and restores it from the trash", async () => {
    const api = new FakeApi(projects);
    const canvas = api.add("Old sync sketch", "p-pdo");
    api.add("Kept");
    const { navigate } = open(api);
    const user = userEvent.setup();
    await screen.findByText("Old sync sketch");

    await user.click(screen.getByRole("button", { name: "Actions for Old sync sketch" }));
    await user.click(await screen.findByRole("menuitem", { name: "Move to trash" }));
    // Said in the core's toast stack, with « Undo ».
    await waitFor(() => expect(toasts.at(-1)?.text).toBe("“Old sync sketch” moved to the trash"));
    expect(screen.queryByTestId(`canvas-row-${canvas.id}`)).not.toBeInTheDocument();
    expect(screen.getByTestId("canvas-sidebar-trash-count")).toHaveTextContent("1");
    const moved = toasts.at(-1)!;
    expect(moved.actionLabel).toBe("Undo");
    act(() => moved.onAction!());
    expect(await screen.findByTestId(`canvas-row-${canvas.id}`)).toBeInTheDocument();
    expect(screen.queryByTestId("canvas-sidebar-trash-count")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Actions for Old sync sketch" }));
    await user.click(await screen.findByRole("menuitem", { name: "Move to trash" }));
    await user.click(screen.getByTestId("canvas-sidebar-trash"));
    expect(navigate).toHaveBeenLastCalledWith("trash");
    const card = await screen.findByTestId(`canvas-trash-${canvas.id}`);
    expect(card).toHaveTextContent("pdo-extensions · deleted just now");
    await user.click(within(card).getByRole("button", { name: "Restore" }));
    expect(api.calls.filter((c) => c.startsWith("restore"))).toHaveLength(2);
    expect(await screen.findByText("The trash is empty.")).toBeInTheDocument();
    expect(within(group("p-pdo")).getByText("Old sync sketch")).toBeInTheDocument();
  });

  it("lists the active nodes of a canvas before moving it to the trash, then they end with it", async () => {
    const api = new FakeApi(projects);
    const canvas = api.add("Agent cockpit", "p-pdo", { nodes: { active: 2, awaiting: 1 } });
    const infra = api.addNode(canvas.id, { name: "Infra agent" });
    await api.startNode(infra.id, {});
    const reviewer = api.addNode(canvas.id, { name: "Reviewer" });
    await api.startNode(reviewer.id, {});
    api.addNode(canvas.id, { name: "Idle" });
    api.calls = [];
    open(api);
    const user = userEvent.setup();
    await screen.findByText("Agent cockpit");

    await user.click(screen.getByRole("button", { name: "Actions for Agent cockpit" }));
    await user.click(await screen.findByRole("menuitem", { name: "Move to trash" }));
    const dialog = await screen.findByRole("dialog", { name: "Move “Agent cockpit” to the trash?" });
    expect(dialog).toHaveTextContent("Its 2 active nodes are terminated:");
    const rows = within(dialog).getAllByTestId("node-row");
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringMatching(/^Infra agentrunning · /),
      expect.stringMatching(/^Reviewerrunning · /),
    ]);
    expect(dialog).toHaveTextContent("Restoring the canvas brings them back, ended.");

    // Cancelled: nothing moves, nothing ends.
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(api.calls).toEqual([]);
    expect(screen.getByTestId(`canvas-row-${canvas.id}`)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Actions for Agent cockpit" }));
    await user.click(await screen.findByRole("menuitem", { name: "Move to trash" }));
    await user.click(await screen.findByRole("button", { name: "Terminate and move to trash" }));
    await waitFor(() => expect(api.calls).toEqual([`trash ${canvas.id}`]));
    expect(api.nodeStore.get(infra.id)?.state).toBe("ended");
    expect(api.nodeStore.get(reviewer.id)?.state).toBe("ended");
    await waitFor(() => expect(toasts.at(-1)?.text).toBe("“Agent cockpit” moved to the trash"));
  });

  it("opens another canvas when its board asks (« Go to node »)", async () => {
    const api = new FakeApi(projects);
    const cockpit = api.add("Agent cockpit", "p-pdo");
    const revamp = api.add("Sign-up revamp", "p-infra");
    const navigate = vi.fn();
    render(
      <CanvasPage
        api={api}
        context={{ path: cockpit.id }}
        navigate={navigate}
        shell={shell()}
        board={({ canvas, onOpenCanvas }) => (
          <button data-testid="board" onClick={() => onOpenCanvas(revamp.id)}>{`board of ${canvas.name}`}</button>
        )}
      />,
    );
    await userEvent.setup().click(await screen.findByText("board of Agent cockpit"));
    expect(await screen.findByTestId("board")).toHaveTextContent("board of Sign-up revamp");
    expect(navigate).toHaveBeenLastCalledWith(revamp.id);
  });

  it("saves what the open board has waiting before moving its canvas to the trash", async () => {
    const api = new FakeApi(projects);
    const canvas = api.add("Open one");
    render(
      <CanvasPage
        api={api}
        context={{ path: canvas.id }}
        navigate={vi.fn()}
        shell={shell()}
        board={({ canvas: c }) => {
          registerFlush(c.id, async () => {
            api.calls.push("flush");
          });
          return <div data-testid="board" />;
        }}
      />,
    );
    const user = userEvent.setup();
    await screen.findByTestId("board");
    await user.click(screen.getByRole("button", { name: "Actions for Open one" }));
    await user.click(await screen.findByRole("menuitem", { name: "Move to trash" }));
    await waitFor(() => expect(api.calls).toEqual(["flush", `trash ${canvas.id}`]));
  });

  it("deletes for good after a confirmation, greyed with its sentence without the right to delete", async () => {
    const api = new FakeApi(projects);
    const mine = api.add("Mine", null, { trashed_at: "2026-10-26T10:00:00.000Z" });
    api.add("Not mine", "p-pdo", {
      trashed_at: "2026-10-26T10:00:00.000Z",
      rights: {
        write: true, trash: true, restore: true, purge: false, choose_folder: true,
        refusals: { purge: CANT_DELETE },
      },
    });
    open(api, "trash");
    const user = userEvent.setup();
    const cards = await screen.findAllByTestId(/canvas-trash-c/);
    expect(cards).toHaveLength(2);
    const refused = within(cards[1]).getByRole("button", { name: "Delete forever" });
    expect(refused).toHaveAttribute("aria-disabled", "true");
    await user.click(refused);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await user.hover(refused);
    expect(screen.getByRole("tooltip")).toHaveTextContent(CANT_DELETE);
    await user.unhover(refused);
    await user.click(within(cards[0]).getByRole("button", { name: "Delete forever" }));
    const confirmation = screen.getByRole("dialog", { name: "Delete this canvas?" });
    expect(confirmation).toHaveTextContent("Mine");
    await user.click(within(confirmation).getByRole("button", { name: "Delete" }));
    expect(api.calls).toEqual([`purge ${mine.id}`]);
    await waitFor(() => expect(screen.queryByTestId(`canvas-trash-${mine.id}`)).not.toBeInTheDocument());
  });

  it("opens a canvas by its deep link, with Projet › Canvas in the header", async () => {
    const api = new FakeApi(projects);
    const canvas = api.add("Agent cockpit", "p-pdo");
    const { shell } = open(api, canvas.id);
    expect(await screen.findByTestId("board")).toHaveTextContent("board of Agent cockpit");
    await waitFor(() => expect(shell.setBreadcrumb).toHaveBeenLastCalledWith(["pdo-extensions", "Agent cockpit"]));
    expect(screen.getByTestId(`canvas-row-${canvas.id}`)).toHaveAttribute("aria-current", "page");
    expect(shell.setActions).toHaveBeenLastCalledWith(expect.anything());
  });

  it("folds its sidebar from a chevron at its edge, and remembers it", async () => {
    // A localStorage that keeps what is written (jsdom's is not reliable here).
    const written = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => written.get(k) ?? null,
      setItem: (k: string, v: string) => void written.set(k, v),
      removeItem: (k: string) => void written.delete(k),
    });
    const api = new FakeApi(projects);
    const canvas = api.add("Agent cockpit", "p-pdo");
    open(api, canvas.id);
    await screen.findByTestId("board");
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Hide sidebar" }));
    expect(screen.queryByTestId("canvas-sidebar")).not.toBeInTheDocument();
    expect(screen.getByTestId("board")).toBeInTheDocument();

    cleanup();
    open(api, canvas.id);
    await screen.findByTestId("board");
    expect(screen.queryByTestId("canvas-sidebar")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Show sidebar" }));
    expect(await screen.findByTestId("canvas-sidebar")).toBeInTheDocument();
    vi.unstubAllGlobals();
  });

  it("opens read-only for who may only read, its gestures greyed with the sentence once at the menu's foot", async () => {
    const api = new FakeApi(projects);
    api.rights = {
      write: false, trash: false, restore: false, purge: false, choose_folder: false,
      refusals: { write: CANT_EDIT, trash: CANT_EDIT, restore: CANT_EDIT, purge: CANT_DELETE, choose_folder: CANT_EDIT },
    };
    const canvas = api.add("Cockpit", "p-pdo");
    open(api, canvas.id);
    expect(await screen.findByTestId("board")).toHaveTextContent("(read only)");
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Actions for Cockpit" }));
    expect(await screen.findByRole("menuitem", { name: "Copy link" })).not.toHaveAttribute("aria-disabled");
    const rename = screen.getByRole("menuitem", { name: "Rename" });
    const trash = screen.getByRole("menuitem", { name: "Move to trash" });
    expect(rename).toHaveAttribute("aria-disabled", "true");
    expect(trash).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("menuitemradio", { name: "pdo-extensions" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getAllByTestId("menu-disabled-reason").map((r) => r.textContent)).toEqual([CANT_EDIT]);
    await user.click(trash);
    expect(api.calls).toEqual([]);
    expect(document.body).not.toHaveTextContent(/Reader|Developer|gives None/);
  });

  it("greys « New canvas » where creating is refused, with the sentence of the refusal", async () => {
    const api = new FakeApi(projects);
    api.add("Sign-up revamp", "p-infra");
    api.createRefusals = { "": CANT_CREATE_OUTSIDE, "p-infra": CANT_CREATE_IN_INFRA };
    open(api);
    const user = userEvent.setup();
    await screen.findByText("Sign-up revamp");
    const inInfra = screen.getByRole("button", { name: "New canvas in Infra" });
    await waitFor(() => expect(inInfra).toHaveAttribute("aria-disabled", "true"));
    await user.click(inInfra);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    fireEvent.mouseEnter(inInfra);
    expect(screen.getByRole("tooltip")).toHaveTextContent(CANT_CREATE_IN_INFRA);
    fireEvent.mouseLeave(inInfra);
    // Allowed in one Projet: « + » opens, on the Projet where it may create.
    expect(screen.getByTestId("canvas-sidebar-new")).not.toHaveAttribute("aria-disabled");
    await user.click(screen.getByTestId("canvas-sidebar-new"));
    const dialog = screen.getByRole("dialog", { name: "New canvas" });
    expect(within(dialog).getByRole("radio", { name: /pdo-extensions/ })).toHaveAttribute("aria-checked", "true");
    const none = within(dialog).getByRole("radio", { name: /No project/ });
    expect(none).toHaveAttribute("aria-disabled", "true");
    await user.click(none);
    expect(none).toHaveAttribute("aria-checked", "false");
    fireEvent.mouseEnter(none);
    expect(screen.getByRole("tooltip")).toHaveTextContent(CANT_CREATE_OUTSIDE);
  });

  it("greys « New canvas » everywhere when creating is refused everywhere", async () => {
    const api = new FakeApi(projects);
    api.createRefusals = { "": CANT_CREATE_OUTSIDE, "p-pdo": CANT_EDIT, "p-infra": CANT_CREATE_IN_INFRA };
    open(api);
    await screen.findByText("No canvas yet");
    await waitFor(() => expect(screen.getByTestId("canvas-sidebar-new")).toHaveAttribute("aria-disabled", "true"));
    const home = within(screen.getByTestId("canvas-home")).getByRole("button", { name: "New canvas" });
    expect(home).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(home);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    fireEvent.mouseEnter(screen.getByTestId("canvas-sidebar-new"));
    expect(screen.getByRole("tooltip")).toHaveTextContent(CANT_CREATE_OUTSIDE);
  });

  it("greys Restore of a canvas in the trash for who may not restore it", async () => {
    const api = new FakeApi(projects);
    const trashed = api.add("Archived", "p-pdo", {
      trashed_at: "2026-10-26T10:00:00.000Z",
      rights: {
        write: false, trash: false, restore: false, purge: false, choose_folder: false,
        refusals: { restore: CANT_EDIT },
      },
    });
    open(api, trashed.id);
    const restore = await screen.findByRole("button", { name: "Restore" });
    expect(restore).toHaveAttribute("aria-disabled", "true");
    await userEvent.setup().click(restore);
    expect(api.calls).toEqual([]);
    fireEvent.mouseEnter(restore);
    expect(screen.getByRole("tooltip")).toHaveTextContent(CANT_EDIT);
  });

  it("says when a linked canvas is in the trash, or gone", async () => {
    const api = new FakeApi(projects);
    const trashed = api.add("Archived", null, { trashed_at: "2026-10-26T10:00:00.000Z" });
    open(api, trashed.id);
    expect(await screen.findByText("“Archived” is in the trash")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Restore" })).toBeInTheDocument();
  });

  it("follows the canvases changed elsewhere, and catches up after a drop", async () => {
    const api = new FakeApi(projects);
    api.add("Scratchpad");
    open(api);
    await screen.findByText("Scratchpad");
    const events = api.eventSockets[0];
    events.to("ouvert");
    const fromCli = api.add("From the CLI", "p-pdo");
    events.deliver({ type: "canvas_created", canvas_id: fromCli.id });
    expect(await screen.findByText("From the CLI")).toBeInTheDocument();
    expect(within(group("p-pdo")).getByText("From the CLI")).toBeInTheDocument();

    events.to("hors_ligne");
    api.add("Missed", "p-infra");
    events.to("ouvert");
    expect(await screen.findByText("Missed")).toBeInTheDocument();
  });

  it("closes its connection when it closes", async () => {
    const api = new FakeApi(projects);
    open(api);
    await screen.findByText("No canvas yet");
    cleanup();
    expect(api.eventSockets.every((s) => s.closed)).toBe(true);
  });

  it("says when a linked canvas no longer exists", async () => {
    open(new FakeApi(projects), "nope");
    expect(await screen.findByText("This canvas no longer exists")).toBeInTheDocument();
  });

  it("shows the active nodes of each canvas in the sidebar, amber when one waits", async () => {
    const api = new FakeApi(projects);
    const busy = api.add("Agent cockpit", "p-pdo", { nodes: { active: 3, awaiting: 1 } });
    const calm = api.add("Canvas architecture", "p-pdo", { nodes: { active: 1, awaiting: 0 } });
    const idle = api.add("Scratchpad");
    open(api);
    const busyRow = await screen.findByTestId(`canvas-row-${busy.id}`);
    expect(within(busyRow).getByTestId("canvas-active-nodes")).toHaveTextContent("3");
    expect(within(busyRow).getByTestId("canvas-active-nodes")).toHaveAttribute("data-awaiting", "true");
    expect(within(busyRow).getByLabelText("3 active nodes, 1 awaiting you")).toBeInTheDocument();
    const calmCount = within(screen.getByTestId(`canvas-row-${calm.id}`)).getByTestId("canvas-active-nodes");
    expect(calmCount).toHaveTextContent("1");
    expect(calmCount).not.toHaveAttribute("data-awaiting");
    expect(within(screen.getByTestId(`canvas-row-${idle.id}`)).queryByTestId("canvas-active-nodes")).not.toBeInTheDocument();
  });
});

/** A localStorage that keeps what is written (jsdom's is not reliable here). */
function stubStorage(initial: Record<string, string> = {}) {
  const written = new Map<string, string>(Object.entries(initial));
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => written.get(k) ?? null,
    setItem: (k: string, v: string) => void written.set(k, v),
    removeItem: (k: string) => void written.delete(k),
  });
  return written;
}

describe("the last Canvas, reopened from the icon", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("reopens the last Canvas shown, without writing the address", async () => {
    const written = stubStorage();
    const api = new FakeApi(projects);
    const canvas = api.add("Agent cockpit", "p-pdo");
    open(api, canvas.id);
    await screen.findByTestId("board");
    await waitFor(() => expect(written.get("pdo-canvas-last")).toBe(canvas.id));

    cleanup();
    const { navigate } = open(api, "");
    expect(await screen.findByTestId("board")).toHaveTextContent("board of Agent cockpit");
    expect(screen.queryByTestId("canvas-home")).not.toBeInTheDocument();
    expect(navigate).not.toHaveBeenCalled();
  });

  it("opens the home, silently, when the last Canvas is in the trash, and forgets it", async () => {
    const api = new FakeApi(projects);
    const trashed = api.add("Archived", null, { trashed_at: "2026-10-26T10:00:00.000Z" });
    const written = stubStorage({ "pdo-canvas-last": trashed.id, "pdo-canvas-sidebar": "hidden" });
    open(api, "");
    expect(await screen.findByTestId("canvas-home")).toBeInTheDocument();
    expect(screen.queryByTestId("canvas-absent")).not.toBeInTheDocument();
    expect(written.has("pdo-canvas-last")).toBe(false);
    expect(screen.getByTestId("canvas-sidebar")).toBeInTheDocument();
    expect(screen.queryByTestId("canvas-sidebar-fold")).not.toBeInTheDocument();
  });

  it("opens the home, silently, when the last Canvas no longer exists, and forgets it", async () => {
    const written = stubStorage({ "pdo-canvas-last": "c-gone" });
    const api = new FakeApi(projects);
    api.add("Scratchpad");
    open(api, "");
    expect(await screen.findByTestId("canvas-home")).toBeInTheDocument();
    expect(screen.queryByText("This canvas no longer exists")).not.toBeInTheDocument();
    expect(written.has("pdo-canvas-last")).toBe(false);
  });

  it("opens the home when the list cannot be read during the restore, the Canvas still remembered", async () => {
    const api = new FakeApi(projects);
    const canvas = api.add("Sketch");
    const written = stubStorage({ "pdo-canvas-last": canvas.id });
    api.canvases = async () => {
      throw new Error("daemon unreachable");
    };
    open(api, "");
    expect(await screen.findByTestId("canvas-home")).toBeInTheDocument();
    await waitFor(() => expect(toasts.at(-1)?.text).toBe("daemon unreachable"));
    expect(written.get("pdo-canvas-last")).toBe(canvas.id);
  });

  it("lets a deep link win, then remembers the Canvas it shows", async () => {
    const api = new FakeApi(projects);
    const first = api.add("First");
    const second = api.add("Second");
    const written = stubStorage({ "pdo-canvas-last": first.id });
    open(api, second.id);
    expect(await screen.findByTestId("board")).toHaveTextContent("board of Second");
    await waitFor(() => expect(written.get("pdo-canvas-last")).toBe(second.id));
  });

  it("lets an address given during the restore win", async () => {
    const api = new FakeApi(projects);
    const first = api.add("First", null, { trashed_at: "2026-10-26T10:00:00.000Z" });
    const second = api.add("Second");
    stubStorage({ "pdo-canvas-last": first.id });
    // The list is read late: the address changes before it arrives.
    let release!: () => void;
    const late = new Promise<void>((resolve) => (release = resolve));
    const read = api.canvases.bind(api);
    let calls = 0;
    api.canvases = async () => {
      if (calls++ === 0) await late;
      return read();
    };
    const board = ({ canvas }: { canvas: { name: string } }) => <div data-testid="board">{`board of ${canvas.name}`}</div>;
    const { rerender } = render(<CanvasPage api={api} context={{ path: "" }} navigate={vi.fn()} board={board} />);
    rerender(<CanvasPage api={api} context={{ path: second.id }} navigate={vi.fn()} board={board} />);
    await act(async () => release());
    expect(await screen.findByTestId("board")).toHaveTextContent("board of Second");
  });

  it("shows the sidebar, without its chevron, when no Canvas is open, then folds it back on a Canvas", async () => {
    const written = stubStorage({ "pdo-canvas-sidebar": "hidden" });
    const api = new FakeApi(projects);
    api.add("Scratchpad");
    open(api, "");
    await screen.findByTestId("canvas-home");
    expect(screen.getByTestId("canvas-sidebar")).toBeInTheDocument();
    expect(screen.queryByTestId("canvas-sidebar-fold")).not.toBeInTheDocument();

    const user = userEvent.setup();
    await user.click(await screen.findByText("Scratchpad"));
    await screen.findByTestId("board");
    expect(screen.queryByTestId("canvas-sidebar")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Show sidebar" })).toBeInTheDocument();
    expect(written.get("pdo-canvas-sidebar")).toBe("hidden");
  });

  it("shows the sidebar when the open Canvas goes to the trash elsewhere, but the Trash keeps it folded", async () => {
    stubStorage({ "pdo-canvas-sidebar": "hidden" });
    const api = new FakeApi(projects);
    const canvas = api.add("Sketch");
    open(api, canvas.id);
    await screen.findByTestId("board");
    expect(screen.queryByTestId("canvas-sidebar")).not.toBeInTheDocument();
    const events = api.eventSockets[0];
    events.to("ouvert");
    await api.moveToTrash(canvas.id);
    events.deliver({ type: "canvas_trashed", canvas_id: canvas.id });
    expect(await screen.findByText("“Sketch” is in the trash")).toBeInTheDocument();
    expect(screen.getByTestId("canvas-sidebar")).toBeInTheDocument();
    expect(screen.queryByTestId("canvas-sidebar-fold")).not.toBeInTheDocument();

    cleanup();
    open(api, "trash");
    await screen.findByTestId(`canvas-trash-${canvas.id}`);
    expect(screen.queryByTestId("canvas-sidebar")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Show sidebar" })).toBeInTheDocument();
  });

  it("shows the sidebar on a linked Canvas in the trash", async () => {
    stubStorage({ "pdo-canvas-sidebar": "hidden" });
    const api = new FakeApi(projects);
    const trashed = api.add("Archived", null, { trashed_at: "2026-10-26T10:00:00.000Z" });
    open(api, trashed.id);
    expect(await screen.findByText("“Archived” is in the trash")).toBeInTheDocument();
    expect(screen.getByTestId("canvas-sidebar")).toBeInTheDocument();
    expect(screen.queryByTestId("canvas-sidebar-fold")).not.toBeInTheDocument();
  });
});
