import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type Room, type Sound } from "./api";
import RoomPage from "./RoomPage";
import { copied, toasts } from "./test/extensionUi";
import { BLOCK, FakeApi } from "./test/fakeApi";

const user = userEvent.setup();

/** The page as the core renders it: its header, and its address. */
function Core({ api, path }: { api: FakeApi; path: string }) {
  const [address, setAddress] = useState(path);
  const [crumbs, setCrumbs] = useState<string[]>([]);
  const [actions, setActions] = useState<ReactNode>(null);
  const [shell] = useState(() => ({ setBreadcrumb: setCrumbs, setActions, setTitle: vi.fn(), close: vi.fn(), setCloseGuard: vi.fn() }));
  return (
    <>
      <header data-testid="header" data-address={address}>
        <span data-testid="crumbs">{crumbs.join(" › ")}</span>
        {actions}
      </header>
      <RoomPage api={api} context={{ path: address }} navigate={setAddress} shell={shell} />
    </>
  );
}

async function open(api: FakeApi, room?: Room) {
  render(<Core api={api} path={room?.id ?? ""} />);
  await waitFor(() => expect(screen.queryByText("Loading…")).not.toBeInTheDocument());
  // The page fills the header after it has rendered.
  if (room) await within(header()).findByRole("button", { name: "Copy link" });
}

const list = () => screen.getByRole("navigation", { name: "Rooms" });
const header = () => screen.getByTestId("header");
const terminal = () => screen.queryByRole("textbox", { name: "Terminal" });
/** Picks `entry` in the ⋯ menu of a Room. */
async function pick(room: string, entry: string) {
  await user.click(within(list()).getByRole("button", { name: `Actions for ${room}` }));
  await user.click(screen.getByRole("menuitem", { name: entry }));
}

describe("the list of rooms", () => {
  it("has one section per project, and says which has no room", async () => {
    const api = new FakeApi();
    api.add("Release planning");
    api.add("Sandbox spike", { state: "ended" });
    await open(api);
    const ours = within(list()).getByRole("region", { name: "pdo-extensions" });
    expect(within(ours).getByRole("button", { name: /^Release planning/ })).toBeInTheDocument();
    expect(within(ours).getByRole("button", { name: /^Sandbox spike/ })).toHaveTextContent("Terminated");
    expect(within(list()).getByRole("region", { name: "acogni-driver" })).toHaveTextContent("No room yet.");
    await user.click(within(ours).getByRole("button", { name: "pdo-extensions" }));
    expect(within(ours).queryByText("Release planning")).not.toBeInTheDocument();
  });

  it("keeps the ⋯ button within the row of its room", async () => {
    const api = new FakeApi();
    api.add("Release planning");
    await open(api);
    // The core's `Menu` wraps the button in a relative box: neither is placed itself.
    const button = within(list()).getByRole("button", { name: "Actions for Release planning" });
    expect(button).not.toHaveClass("absolute");
    expect(button.parentElement?.parentElement).toHaveClass("absolute", "inset-y-0", "items-center");
  });

  it("follows what happens elsewhere", async () => {
    const api = new FakeApi();
    await open(api);
    api.add("From elsewhere");
    act(() => api.socket.deliver({ type: "rooms" }));
    expect(await within(list()).findByText("From elsewhere")).toBeInTheDocument();
  });

  it("says why it could not be read, and tries again", async () => {
    const api = new FakeApi();
    const read = api.rooms;
    api.rooms = () => Promise.reject(new Error("PDO answered with the error 502."));
    await open(api);
    expect(screen.getByText("PDO answered with the error 502.")).toBeInTheDocument();
    api.rooms = read;
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("No room yet")).toBeInTheDocument();
  });
});

describe("opening a room", () => {
  it("asks for a name and a project, then shows its terminal", async () => {
    const api = new FakeApi();
    await open(api);
    await user.click(within(list()).getByRole("button", { name: "New room in acogni-driver" }));
    const dialog = screen.getByRole("dialog", { name: "New room" });
    expect(within(dialog).getByRole("radio", { name: "acogni-driver" })).toBeChecked();
    expect(within(dialog).getByRole("button", { name: "Open room" })).toBeDisabled();
    await user.type(within(dialog).getByRole("textbox", { name: "Name (it cannot be changed later)" }), "Release planning");
    await user.click(within(dialog).getByRole("radio", { name: "pdo-extensions" }));
    await user.click(within(dialog).getByRole("button", { name: "Open room" }));
    await waitFor(() => expect(terminal()).toHaveAttribute("data-session", "pdo-hosted-1"));
    expect(api.calls).toEqual(["open Release planning p1"]);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(header()).toHaveAttribute("data-address", "pdo-hosted-1");
    expect(screen.getByTestId("crumbs")).toHaveTextContent("pdo-extensions › Release planning");
  });

  it("says that a name is taken, until it changes", async () => {
    const api = new FakeApi();
    api.add("Release planning");
    await open(api);
    await user.click(within(list()).getByRole("button", { name: "New room" }));
    const name = screen.getByRole("textbox", { name: /^Name/ });
    await user.type(name, "Release planning{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("A room already has this name.");
    expect(name).toBeInvalid();
    await user.type(name, " 2");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(terminal()).toBeInTheDocument());
  });

  it("says any other refusal in the dialog", async () => {
    const api = new FakeApi();
    api.failure = new ApiError("Session cap reached (4/4 live sessions).", "core");
    await open(api);
    await user.click(within(list()).getByRole("button", { name: "New room" }));
    await user.type(screen.getByRole("textbox", { name: /^Name/ }), "One{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Session cap reached (4/4 live sessions).");
  });

  it("is greyed with the sentence of the refusal where I may not", async () => {
    const api = new FakeApi();
    api.openRefusals = { p1: "Ask a Maintainer of pdo-extensions." };
    await open(api);
    const refused = within(list()).getByRole("button", { name: "New room in pdo-extensions" });
    await waitFor(() => expect(refused).toHaveAttribute("aria-disabled", "true"));
    await user.hover(refused);
    expect(screen.getByRole("tooltip")).toHaveTextContent("Ask a Maintainer of pdo-extensions.");
    // Another Project takes it.
    await user.click(within(list()).getByRole("button", { name: "New room" }));
    expect(screen.getByRole("radio", { name: "acogni-driver" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "pdo-extensions" })).toHaveAttribute("aria-disabled", "true");
  });

  it("is greyed everywhere when no project takes it", async () => {
    const api = new FakeApi();
    api.openRefusals = { p1: "Not you.", p2: "Not you." };
    await open(api);
    await waitFor(() => expect(within(list()).getByRole("button", { name: "New room" })).toHaveAttribute("aria-disabled", "true"));
  });
});

describe("a live room", () => {
  it("shows an empty shared screen between the list and Claude", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning"));
    expect(screen.getByRole("region", { name: "Shared screen" })).toHaveTextContent("Claude has not shown anything yet");
    const claude = screen.getByRole("complementary", { name: "Claude" });
    expect(claude).toHaveTextContent("Running");
    expect(terminal()).toHaveAttribute("data-session", "pdo-hosted-1");
    // The core's terminal takes the height left by its parent's column.
    expect(screen.getByTestId("room-terminal")).toHaveClass("flex", "flex-col", "flex-1");
  });

  it("sends to the terminal while Claude asks its first question, and sees the answer", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const api = new FakeApi();
      const room = api.add("Release planning", { first_question: true });
      await open(api, room);
      expect(screen.getByText("First, answer Claude's question in the terminal.")).toBeInTheDocument();
      expect(screen.getByRole("complementary", { name: "Claude" })).toHaveTextContent("Waiting for you");
      api.change(room.id, { first_question: false });
      await act(() => vi.advanceTimersByTimeAsync(3100));
      expect(screen.queryByText("First, answer Claude's question in the terminal.")).not.toBeInTheDocument();
      expect(screen.getByRole("complementary", { name: "Claude" })).toHaveTextContent("Running");
      // Then it stops asking.
      const reads = api.reads;
      await act(() => vi.advanceTimersByTimeAsync(10_000));
      expect(api.reads).toBe(reads);
    } finally {
      vi.useRealTimers();
    }
  });

  it("copies its link", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning"));
    await user.click(within(header()).getByRole("button", { name: "Copy link" }));
    expect(copied).toEqual([`${window.location.origin}/#/ext/room/topbar/end/pdo-hosted-1`]);
  });

  it("keeps Escape in the terminal from closing the page", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning"));
    // `false`: prevented, the core leaves the page open.
    expect(fireEvent.keyDown(terminal()!, { key: "Escape" })).toBe(false);
    expect(fireEvent.keyDown(screen.getByTestId("room-page"), { key: "Escape" })).toBe(true);
  });

  it("says why it cannot be terminated", async () => {
    const api = new FakeApi();
    const refusals = { call: null, terminate: "Ask its owner.", relaunch: null, delete: null };
    await open(api, api.add("Release planning", { refusals }));
    const terminate = within(header()).getByRole("button", { name: "Terminate" });
    expect(terminate).toHaveAttribute("aria-disabled", "true");
    await user.click(terminate);
    expect(api.calls).toEqual([]);
  });
});

describe("the sound of a room", () => {
  const MISSING: Sound = {
    state: "missing",
    packages: ["pulseaudio", "libasound2-plugins"],
    command: "sudo apt install pulseaudio libasound2-plugins",
  };
  const banner = () => screen.queryByText(/^No sound/)?.closest("[role]");
  const callButton = () => screen.getByRole("button", { name: "Call" });

  it("says nothing when it is ready, or about to be", async () => {
    const api = new FakeApi();
    const room = api.add("Release planning", { sound: { state: "starting" } });
    await open(api, room);
    expect(banner()).toBeUndefined();
    api.change(room.id, { sound: { state: "ready" } });
    act(() => api.socket.deliver({ type: "rooms" }));
    await waitFor(() => expect(api.reads).toBeGreaterThan(1));
    expect(banner()).toBeUndefined();
  });

  it("names the missing packages, copies the command and checks again, the terminal still there", async () => {
    const api = new FakeApi();
    const room = api.add("Release planning", { sound: MISSING });
    await open(api, room);
    expect(banner()).toHaveTextContent("No sound: two packages are missing on the machine that runs PDO");
    expect(banner()).toHaveTextContent("sudo apt install pulseaudio libasound2-plugins. Until then, work with Claude in the terminal.");
    expect(terminal()).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Copy command" }));
    expect(copied).toEqual([MISSING.command]);

    api.soundFound = { state: "missing", packages: ["libasound2-plugins"], command: "sudo apt install libasound2-plugins" };
    await user.click(screen.getByRole("button", { name: "Check again" }));
    expect(await screen.findByText("No sound: a package is missing on the machine that runs PDO")).toBeInTheDocument();
    expect(toasts.at(-1)?.text).toBe("The packages are still missing.");

    api.soundFound = { state: "ready" };
    await user.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(banner()).toBeUndefined());
  });

  it("has nothing to check where a new check changes nothing", async () => {
    for (const [sound, title] of [
      [{ state: "unsupported" }, "No sound on this machine: Room needs Linux"],
      [{ state: "not_given" }, "No sound: this room was launched without it"],
    ] as [Sound, string][]) {
      const api = new FakeApi();
      await open(api, api.add("Release planning", { sound }));
      expect(screen.getByText(title)).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Check again" })).not.toBeInTheDocument();
      cleanup();
    }
  });

  it("says why it did not start, and lets try again", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning", { sound: { state: "failed", reason: "PulseAudio did not start: no space." } }));
    expect(banner()).toHaveTextContent("PulseAudio did not start: no space.");
    expect(screen.queryByRole("button", { name: "Copy command" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Check again" })).toBeEnabled();
  });

  it("greys Call with the reason", async () => {
    const api = new FakeApi();
    const room = api.add("Release planning", { sound: MISSING });
    await open(api, room);
    expect(callButton()).toHaveAttribute("aria-disabled", "true");
    await user.hover(callButton());
    expect(screen.getByRole("tooltip")).toHaveTextContent("No sound: two packages are missing on the machine that runs PDO.");
    expect(within(list()).getByRole("region", { name: "Call" })).toHaveTextContent("through your Claude account");
    // Without a person of the instance behind it, no first name.
    for (const [launched_by, said] of [
      [{ actor: { kind: "local_operator" }, name: "Local operator", avatar_url: null }, "through Local operator's Claude account. What you ask runs with Local operator's rights."],
      [null, "through the Claude account of the person who launched this room"],
    ] as const) {
      api.change(room.id, { mine: false, launched_by });
      act(() => api.socket.deliver({ type: "rooms" }));
      await waitFor(() => expect(within(list()).getByRole("region", { name: "Call" })).toHaveTextContent(said));
    }
  });

  it("offers no call in a terminated room", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning", { state: "ended" }));
    expect(screen.queryByRole("button", { name: "Call" })).not.toBeInTheDocument();
    expect(banner()).toBeUndefined();
  });
});

describe("the end of a room", () => {
  it("terminates without a question, then relaunches the same room", async () => {
    const api = new FakeApi();
    await open(api, api.add("Sandbox spike"));
    await user.click(within(header()).getByRole("button", { name: "Terminate" }));
    expect(await screen.findByText("“Sandbox spike” is terminated")).toBeInTheDocument();
    expect(terminal()).not.toBeInTheDocument();
    expect(within(header()).queryByRole("button", { name: "Terminate" })).not.toBeInTheDocument();
    expect(within(header()).getByRole("button", { name: "Copy link" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Relaunch" }));
    await waitFor(() => expect(terminal()).toHaveAttribute("data-session", "pdo-hosted-1"));
    expect(api.calls).toEqual(["terminate pdo-hosted-1", "relaunch pdo-hosted-1"]);
  });

  it("follows a room relaunched anew, for want of a conversation, and says so", async () => {
    const api = new FakeApi();
    const room = api.add("Sandbox spike", { state: "ended" });
    api.speechless.add(room.id);
    await open(api, room);
    await user.click(screen.getByRole("button", { name: "Relaunch" }));
    await waitFor(() => expect(terminal()).toHaveAttribute("data-session", "pdo-hosted-1-anew"));
    expect(header()).toHaveAttribute("data-address", "pdo-hosted-1-anew");
    expect(within(list()).getAllByRole("button", { name: /^Sandbox spike/ })).toHaveLength(1);
    expect(toasts).toMatchObject([{ text: "“Sandbox spike” had no conversation to go on with: Claude starts a new one.", kind: "info" }]);
  });

  it("does not leave the room I went to while another was relaunched anew", async () => {
    const api = new FakeApi();
    const room = api.add("Sandbox spike", { state: "ended" });
    api.add("Release planning");
    api.speechless.add(room.id);
    const relaunch = api.relaunch;
    let answer = () => {};
    api.relaunch = async (id) => {
      await new Promise<void>((resolve) => (answer = resolve));
      return relaunch(id);
    };
    await open(api, room);
    await user.click(screen.getByRole("button", { name: "Relaunch" }));
    await user.click(within(list()).getByRole("button", { name: /^Release planning/ }));
    await act(async () => answer());
    await waitFor(() => expect(within(list()).queryByText("Terminated")).not.toBeInTheDocument());
    expect(header()).toHaveAttribute("data-address", "pdo-hosted-2");
  });

  it("deletes after a confirmation, and leaves the room", async () => {
    const api = new FakeApi();
    await open(api, api.add("Sandbox spike", { state: "ended" }));
    await user.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = screen.getByRole("dialog", { name: "Delete “Sandbox spike”?" });
    expect(api.calls).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(within(list()).queryByText("Sandbox spike")).not.toBeInTheDocument();
    expect(header()).toHaveAttribute("data-address", "");
  });

  it("offers the same gestures in the menu of the list", async () => {
    const api = new FakeApi();
    api.add("Sandbox spike");
    await open(api);
    await pick("Sandbox spike", "Terminate");
    await within(list()).findByText("Terminated");
    await pick("Sandbox spike", "Relaunch");
    await waitFor(() => expect(within(list()).queryByText("Terminated")).not.toBeInTheDocument());
    await pick("Sandbox spike", "Copy link");
    expect(copied).toHaveLength(1);
  });

  it("says why a gesture failed", async () => {
    const api = new FakeApi();
    await open(api, api.add("Sandbox spike", { state: "ended" }));
    api.failure = new ApiError("Session cap reached.", "core");
    await user.click(screen.getByRole("button", { name: "Relaunch" }));
    await waitFor(() => expect(toasts).toMatchObject([{ text: "Session cap reached.", kind: "error" }]));
    expect(screen.getByRole("button", { name: "Relaunch" })).toBeEnabled();
  });

  it("says that a room is gone", async () => {
    const api = new FakeApi();
    render(<Core api={api} path="pdo-hosted-gone" />);
    expect(await screen.findByText("This room no longer exists")).toBeInTheDocument();
  });
});

describe("the claude-voice harness", () => {
  const without = () => {
    const api = new FakeApi();
    api.harnessNow = { ...api.harnessNow, state: "missing" };
    return api;
  };

  it("is added in one gesture, which lets rooms open", async () => {
    const api = without();
    await open(api);
    expect(screen.getByText("Room needs the claude-voice harness")).toBeInTheDocument();
    expect(screen.getByText("~/.pdo/harnesses/descriptors.yaml")).toBeInTheDocument();
    expect(within(list()).getByRole("button", { name: "New room" })).toHaveAttribute("aria-disabled", "true");
    await user.click(screen.getByRole("button", { name: "Add it" }));
    await waitFor(() => expect(screen.queryByText("Room needs the claude-voice harness")).not.toBeInTheDocument());
    expect(within(list()).getByRole("button", { name: "New room" })).not.toHaveAttribute("aria-disabled");
  });

  it("is copied by hand when the file cannot be changed safely", async () => {
    const api = without();
    api.added = "by_hand";
    await open(api);
    await user.click(screen.getByRole("button", { name: "Add it" }));
    expect(await screen.findByText("Add the claude-voice harness by hand")).toBeInTheDocument();
    expect(screen.getByLabelText("The claude-voice harness").textContent).toBe(BLOCK);
    await user.click(screen.getByRole("button", { name: "Copy block" }));
    expect(copied).toEqual([BLOCK]);
    // Still missing: the block stays.
    await user.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(toasts.at(-1)?.kind).toBe("warning"));
    expect(screen.getByText("Add the claude-voice harness by hand")).toBeInTheDocument();
    api.harnessNow = { ...api.harnessNow, state: "declared" };
    await user.click(screen.getByRole("button", { name: "Check again" }));
    expect(await screen.findByText("No room yet")).toBeInTheDocument();
  });

  it("says why I may not add it", async () => {
    const api = without();
    api.harnessNow = { ...api.harnessNow, refusal: "Ask an Administrator." };
    await open(api);
    await user.click(screen.getByRole("button", { name: "Add it" }));
    expect(api.calls).toEqual([]);
    expect(screen.getByRole("tooltip")).toHaveTextContent("Ask an Administrator.");
  });
});

describe("the side panels", () => {
  const rail = (side: string) => screen.queryByTestId(`room-rail-${side}`);

  it("fold to a strip by their button and by [ and ]", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning", { first_question: true }));
    await user.keyboard("[[");
    expect(rail("left")).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Rooms" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Show the rooms" }));
    expect(list()).toBeInTheDocument();
    await user.keyboard("]");
    // Folded, what Claude does stays in sight.
    expect(within(rail("right")!).getByRole("img", { name: "Waiting for you" })).toBeInTheDocument();
    expect(terminal()).not.toBeInTheDocument();
    await user.keyboard("]");
    await user.click(screen.getByRole("button", { name: "Hide Claude" }));
    expect(rail("right")).toBeInTheDocument();
  });

  it("take their keys before the core, whose own panels are under the page", async () => {
    const underneath = vi.fn();
    const core = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      e.preventDefault();
      underneath(e.key);
    };
    window.addEventListener("keydown", core);
    try {
      const api = new FakeApi();
      await open(api, api.add("Release planning"));
      fireEvent.keyDown(document.body, { key: "[" });
      fireEvent.keyDown(document.body, { key: "]" });
      expect(rail("left")).toBeInTheDocument();
      expect(rail("right")).toBeInTheDocument();
      expect(underneath).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", core);
    }
  });

  it("do not fold while typing in the terminal", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning"));
    await user.type(terminal()!, "a[[0]");
    expect(terminal()).toHaveValue("a[0]");
    expect(rail("left")).not.toBeInTheDocument();
  });

  it("fold together to enlarge the shared screen, and come back", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning"));
    await user.click(screen.getByRole("button", { name: "Enlarge" }));
    expect(rail("left")).toBeInTheDocument();
    expect(rail("right")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Restore" }));
    expect(list()).toBeInTheDocument();
    expect(terminal()).toBeInTheDocument();
  });

  it("keep the width given to Claude, between 280 and 720 px", async () => {
    const api = new FakeApi();
    await open(api, api.add("Release planning"));
    const edge = screen.getByRole("separator", { name: "Resize Claude" });
    expect(edge).toHaveAttribute("aria-valuenow", "400");
    fireEvent.keyDown(edge, { key: "ArrowLeft" });
    expect(edge).toHaveAttribute("aria-valuenow", "416");
    for (let i = 0; i < 30; i++) fireEvent.keyDown(edge, { key: "ArrowRight" });
    expect(edge).toHaveAttribute("aria-valuenow", "280");
    expect(localStorage.getItem("pdo-room-claude-width")).toBe("280");
  });
});
