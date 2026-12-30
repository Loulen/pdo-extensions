import { act, fireEvent, render, screen as page, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Room, Screen } from "./api";
import { insideSharedScreen } from "./pdoScreen";
import RoomPage from "./RoomPage";
import { FakeApi } from "./test/fakeApi";

const MAP: Screen = { revision: 1, document: 1, title: "What is left", kind: "page", href: "/ext/room/v1/rooms/pdo-hosted-1/page?v=1" };
const TASK: Screen = { revision: 5, document: 5, title: "ROOM-7", kind: "pdo", href: "/#/ext/pm/topbar/end/tache/ROOM-7" };
const SITE: Screen = { revision: 6, document: 6, title: "fr.wikipedia.org", kind: "site", href: "https://fr.wikipedia.org/" };

async function open(shown: Screen | null, extra: Partial<Room> = {}) {
  const api = new FakeApi();
  const room = api.add("Canvas bugs", { screen: shown, ...extra });
  render(<RoomPage api={api} context={{ path: room.id }} />);
  await page.findByRole("region", { name: "Shared screen" });
  const show = async (next: Screen | null) => {
    api.change(room.id, { screen: next });
    act(() => api.socket.deliver({ type: "screen", room: room.id, revision: next?.revision ?? null }));
    await waitFor(() => expect(centre().getByRole("heading", { level: 2, name: next?.title ?? "Shared screen" })).toBeInTheDocument());
  };
  return { api, room, show };
}

const centre = () => within(page.getByRole("region", { name: "Shared screen" }));
const frame = (title: string) => [...frames()].find((f) => f.title === title)!;
const frames = () => page.getByRole("region", { name: "Shared screen" }).querySelectorAll("iframe");

afterEach(() => vi.restoreAllMocks());

describe("the shared screen", () => {
  it("says what to ask for while it is empty", async () => {
    await open(null);
    expect(centre().getByText("Claude has not shown anything yet")).toBeInTheDocument();
    expect(centre().getAllByRole("listitem").map((e) => e.textContent)).toEqual([
      "“Draw a mind map of what is left”",
      "“Show us ROOM-7”",
      "“Open the Wikipedia page on WebRTC”",
    ]);
    expect(centre().queryByText("Same for everyone")).not.toBeInTheDocument();
    expect(centre().getAllByRole("button")).toHaveLength(1);
  });

  it("shows what Claude shows without a reload, and says it for two seconds", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const { show } = await open(null);
      await show(MAP);
      expect(centre().getByRole("status")).toHaveTextContent("Claude just updated it");
      await act(() => vi.advanceTimersByTimeAsync(2100));
      expect(centre().getByRole("status")).toHaveTextContent("Same for everyone");
      await show(null);
      expect(centre().getByText("Claude has not shown anything yet")).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("does not call new what was there on arrival, nor another room's content", async () => {
    const { api } = await open(MAP);
    expect(centre().getByRole("status")).toHaveTextContent("Same for everyone");
    api.add("Release planning", { screen: TASK });
    act(() => api.socket.deliver({ type: "rooms" }));
    await userEvent.click(await page.findByRole("button", { name: /^Release planning/ }));
    expect(centre().getByRole("heading", { name: "ROOM-7" })).toBeInTheDocument();
    expect(centre().getByRole("status")).toHaveTextContent("Same for everyone");
  });

  it("shows under the banner of a sound that is missing, and stays when the sound comes", async () => {
    const command = "sudo apt install pulseaudio";
    const { api, show } = await open(MAP, { sound: { state: "missing", packages: ["pulseaudio"], command } });
    const problem = "No sound: a package is missing on the machine that runs PDO";
    expect(page.getByText(problem)).toBeInTheDocument();
    const shown = frame("What is left");
    expect(shown).toBeInTheDocument();
    api.soundFound = { state: "ready" };
    await userEvent.click(page.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(page.queryByText(problem)).not.toBeInTheDocument());
    // The same frame: it did not load again.
    expect(frame("What is left")).toBe(shown);
    await show(SITE);
    expect(frame("fr.wikipedia.org")).toBeInTheDocument();
  });

  it("opens the same address in a new tab, which cannot reach this one", async () => {
    const opened = vi.spyOn(window, "open").mockReturnValue(null);
    await open(MAP);
    await userEvent.click(centre().getByRole("button", { name: "Open in a new tab" }));
    expect(opened).toHaveBeenCalledWith(MAP.href, "_blank", "noopener");
  });
});

describe("a page Claude wrote", () => {
  /** jsdom loads no frame: what the page would be, one level down. */
  function within1(shown: HTMLIFrameElement) {
    const inner = { postMessage: vi.fn() };
    Object.defineProperty(shown, "contentWindow", { value: { 0: inner }, configurable: true });
    const says = (data: unknown, source: unknown = inner) => {
      const event = new MessageEvent("message", { data });
      Object.defineProperty(event, "source", { value: source });
      window.dispatchEvent(event);
    };
    return { inner, says };
  }

  it("runs its scripts, isolated from PDO", async () => {
    await open(MAP);
    expect(frame("What is left")).toHaveAttribute("sandbox", "allow-scripts");
    expect(frame("What is left")).toHaveAttribute("src", MAP.href);
  });

  it("keeps its scroll position through a correction, not into another page", async () => {
    const { show } = await open(MAP);
    const before = frame("What is left");
    const first = within1(before);
    first.says({ pdoRoom: "scroll", scrolls: { "": [0, 420] } });
    first.says({ pdoRoom: "scroll", scrolls: { "": [0, 1] } }, window);

    await show({ ...MAP, revision: 2, title: "What is left now", href: "/ext/room/v1/rooms/pdo-hosted-1/page?v=2" });
    const after = frame("What is left now");
    expect(after).not.toBe(before);
    const second = within1(after);
    second.says({ pdoRoom: "ready" });
    expect(second.inner.postMessage).toHaveBeenCalledWith({ pdoRoom: "scroll", scrolls: { "": [0, 420] } }, "*");

    await show({ ...MAP, revision: 3, document: 3, title: "Something else" });
    const third = within1(frame("Something else"));
    third.says({ pdoRoom: "ready" });
    expect(third.inner.postMessage).toHaveBeenCalledWith({ pdoRoom: "scroll", scrolls: {} }, "*");
  });
});

describe("a remote site", () => {
  it("cannot navigate PDO", async () => {
    await open(SITE);
    // Nothing more: neither `allow-top-navigation` nor a window out of the sandbox.
    const allowed = frame("fr.wikipedia.org").getAttribute("sandbox")!.split(" ");
    expect(allowed.sort()).toEqual(["allow-forms", "allow-popups", "allow-same-origin", "allow-scripts"]);
  });

  it("does not get out of its sandbox at the origin of PDO", async () => {
    await open({ ...SITE, href: `${window.location.origin}/x` });
    expect(frame("fr.wikipedia.org").getAttribute("sandbox")).not.toContain("allow-same-origin");
  });
});

describe("a screen of PDO", () => {
  /** jsdom loads no frame: an empty document, as PDO's. */
  const loaded = (shown: HTMLIFrameElement) => {
    shown.contentDocument!.write("<!doctype html><head></head><body></body>");
    return shown;
  };

  it("is shown without its top bar, once this is done", async () => {
    await open(TASK);
    const shown = loaded(frame("ROOM-7"));
    expect(shown).toHaveAttribute("src", "/?shared-screen#/ext/pm/topbar/end/tache/ROOM-7");
    expect(shown).not.toHaveAttribute("sandbox");
    expect(shown).toHaveClass("invisible");
    fireEvent.load(shown);
    expect(shown).not.toHaveClass("invisible");
    expect(shown.contentDocument!.head.textContent).toContain(".sh-tb");
  });

  it("opens no room within a room", async () => {
    await open(TASK);
    const within = loaded(frame("ROOM-7")).contentWindow as Window;
    expect(insideSharedScreen(window)).toBe(false);
    expect(insideSharedScreen(within)).toBe(true);
    // Deeper too: a page of an extension has frames.
    const deeper = within.document.createElement("iframe");
    within.document.body.append(deeper);
    expect(insideSharedScreen(deeper.contentWindow as Window)).toBe(true);
  });

  it("says so instead of the rooms", () => {
    const holder = document.createElement("iframe");
    holder.setAttribute("data-room-shared-screen", "");
    vi.spyOn(window, "frameElement", "get").mockReturnValue(holder);
    const api = new FakeApi();
    render(<RoomPage api={api} />);
    expect(page.getByText("A room cannot be shown inside a room")).toBeInTheDocument();
    expect(page.queryByRole("navigation", { name: "Rooms" })).not.toBeInTheDocument();
    expect(api.reads).toBe(0);
  });
});

it("shows one frame at a time", async () => {
  const { show } = await open(MAP);
  for (const next of [TASK, SITE]) {
    await show(next);
    expect(frames()).toHaveLength(1);
  }
});
