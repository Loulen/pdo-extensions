import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Room, Screen } from "../api";
import RoomPage from "../RoomPage";
import { toasts } from "../test/extensionUi";
import { FakeApi } from "../test/fakeApi";
import { BOB, ME, fakeCall } from "../test/fakeCall";
import { FakeSocket } from "../test/fakeSocket";
import CallBar from "./CallBar";
import type { RoomCall } from "./call";

const user = userEvent.setup();
const PAGE = "#/ext/room/topbar/end/";

/** An API whose each reader has a socket of its own, as the page and the bar do. */
class SharedApi extends FakeApi {
  opened: FakeSocket[] = [];
  events = () => {
    const socket = new FakeSocket("/ext/room/v1/events");
    this.opened.push(socket);
    return socket;
  };
  /** What the daemon tells to whoever listens. */
  tell(message: object) {
    act(() => this.opened.filter((s) => !s.closed).forEach((s) => s.deliver(message)));
  }
}

/** PDO, as far as the bar sees it: the banner above every screen, and the page at the address. */
function Pdo({ api, call }: { api: FakeApi; call: RoomCall }) {
  const [hash, setHash] = useState(window.location.hash);
  useEffect(() => {
    const follow = () => setHash(window.location.hash);
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  }, []);
  const path = hash.startsWith(PAGE) ? hash.slice(PAGE.length) : null;
  return (
    <>
      <div data-testid="banner">
        <CallBar api={api} call={call} />
      </div>
      {path === null ? (
        <main>A Run</main>
      ) : (
        <RoomPage api={api} call={call} context={{ path }} navigate={(to) => (window.location.hash = PAGE + to)} />
      )}
    </>
  );
}

const banner = () => screen.getByTestId("banner");
const bar = () => within(banner()).getByRole("region", { name: "In call" });
const inBar = () => within(bar());
const goTo = async (hash: string) => {
  await act(async () => {
    window.location.hash = hash;
    window.dispatchEvent(new HashChangeEvent("hashchange"));
  });
};
const page = (revision: number): Screen => ({ revision, document: 1, title: "Map", kind: "page", href: `/page?v=${revision}` });

/** In the call of « Canvas bugs », Claude listening, its page on screen. */
async function inCall(extra: Partial<Room> = {}) {
  const api = new SharedApi();
  const room = api.add("Canvas bugs", extra);
  const fake = fakeCall();
  window.location.hash = PAGE + room.id;
  const pdo = render(<Pdo api={api} call={fake.call} />);
  await user.click(await screen.findByRole("button", { name: "Call" }));
  await waitFor(() => expect(fake.sockets).toHaveLength(1));
  await act(async () => fake.join());
  act(() => fake.tell("listening"));
  return { ...fake, api, room, pdo };
}

/** The same, on another screen of PDO, whose bar has read the Rooms. */
async function elsewhere(extra: Partial<Room> = {}) {
  const scene = await inCall(extra);
  await goTo("#/runs/1");
  await act(async () => scene.api.opened.at(-1)!.to("ouvert"));
  return scene;
}

beforeEach(() => window.history.replaceState(null, "", "/"));
afterEach(() => vi.unstubAllGlobals());

describe("the bar of my call", () => {
  it("takes no room without a call, nor above the page of Room", async () => {
    const api = new SharedApi();
    const fake = fakeCall();
    const { unmount } = render(<Pdo api={api} call={fake.call} />);
    expect(banner()).toBeEmptyDOMElement();
    expect(api.opened).toEqual([]);
    unmount();

    const scene = await inCall();
    expect(banner()).toBeEmptyDOMElement();
    // Another Room on screen: my card tells my call there too.
    const other = scene.api.add("Release planning");
    await goTo(PAGE + other.id);
    expect(banner()).toBeEmptyDOMElement();
    expect(screen.getByRole("region", { name: "In call" })).toHaveTextContent("Canvas bugs");
  });

  it("follows me on the other screens, where the call goes on", async () => {
    const { media, sockets, terminal, tell, room } = await elsewhere();
    expect(bar()).toHaveTextContent("Canvas bugs");
    expect(inBar().getByRole("group", { name: "Claude" })).toHaveTextContent("ClaudeListening");
    expect(inBar().getByRole("list", { name: "People in the call" })).toHaveTextContent("You");
    expect(sockets[0].closed).toBe(false);
    expect(terminal.done).toEqual([`call ${room.id}`]);
    media.live!.said(new Uint8Array([1, 2]).buffer);
    expect(sockets[0].bytes).toEqual([new Uint8Array([1, 2])]);
    act(() => sockets[0].deliver(new Uint8Array([3, 4]).buffer));
    expect(media.played).toHaveLength(1);
    act(() => tell("speaking"));
    expect(inBar().getByRole("group", { name: "Claude" })).toHaveTextContent("Speaking");
  });

  it("goes back to the Room by its name, and gives way to its page", async () => {
    const { room, media, sockets } = await elsewhere();
    await user.click(inBar().getByRole("button", { name: "Canvas bugs" }));
    expect(window.location.hash).toBe(PAGE + room.id);
    await waitFor(() => expect(banner()).toBeEmptyDOMElement());
    expect(await screen.findByRole("region", { name: "In call" })).toHaveTextContent("Canvas bugs");
    expect(media.live).not.toBeNull();
    expect(sockets[0].closed).toBe(false);
  });

  it("goes back even when the address names the Room already", async () => {
    const { room } = await elsewhere();
    window.history.replaceState(null, "", PAGE + room.id);
    await user.click(inBar().getByRole("button", { name: "Canvas bugs" }));
    await waitFor(() => expect(banner()).toBeEmptyDOMElement());
  });

  it("mutes, and calls Claude again", async () => {
    const { media, terminal, tell, say, room } = await elsewhere();
    await user.click(inBar().getByRole("button", { name: "Mute" }));
    expect(media.live!.muted).toBe(true);
    expect(inBar().getByRole("img", { name: "Muted" })).toBeInTheDocument();
    act(() => tell("ended"));
    expect(bar()).toHaveTextContent("Call ended");
    await user.click(inBar().getByRole("button", { name: "Call Claude again" }));
    await act(async () => say({ type: "call_claude" }));
    expect(terminal.done).toEqual([`call ${room.id}`, `call ${room.id}`]);
  });

  it("hangs up, with no terminal on screen", async () => {
    const { media, terminal, tell, sockets, room } = await elsewhere();
    expect(screen.queryByRole("textbox", { name: "Terminal" })).not.toBeInTheDocument();
    await user.click(inBar().getByRole("button", { name: "Hang up" }));
    expect(media.live).toBeNull();
    expect(terminal.done.at(-1)).toBe(`hang up ${room.id}, microphone off`);
    expect(bar()).toHaveTextContent("Hanging up…");
    act(() => tell("ended"));
    await waitFor(() => expect(banner()).toBeEmptyDOMElement());
    expect(sockets[0].closed).toBe(true);
    expect(toasts).toEqual([]);
  });

  it("names the others by their first name, and says who is muted", async () => {
    const { sockets } = await elsewhere();
    act(() => sockets[0].deliver({ type: "call", call: { claude: "listening", paused_by: null, participants: [ME, { ...BOB, muted: true }] } }));
    const [me, bob] = inBar().getAllByRole("listitem");
    expect(me).toHaveTextContent("You");
    expect(bob).toHaveTextContent(/Bob$/);
    expect(within(bob).getByRole("img", { name: "Bob Leroy" })).toBeInTheDocument();
    expect(within(bob).getByRole("img", { name: "Muted" })).toBeInTheDocument();
  });

  it("pauses Claude for the whole room, and says who did", async () => {
    const { around, tell, sockets } = await elsewhere();
    await user.click(inBar().getByRole("button", { name: "Pause Claude" }));
    expect(sockets[0].sent.at(-1)).toEqual({ type: "pause", paused: true });
    around.others = [BOB];
    around.paused_by = BOB;
    act(() => tell("listening"));
    expect(inBar().getByRole("group", { name: "Claude" })).toHaveTextContent("ClaudePaused by Bob");
    expect(bar()).not.toHaveAttribute("data-waiting");
    await user.click(inBar().getByRole("button", { name: "Resume Claude" }));
    expect(sockets[0].sent.at(-1)).toEqual({ type: "pause", paused: false });
    // An answer Claude waits for comes first.
    act(() => tell("waiting"));
    expect(bar()).toHaveTextContent("Waiting for you");
  });

  it("leaves Claude with those who stay when I hang up", async () => {
    const { around, tell, sockets, terminal, media } = await elsewhere();
    around.others = [BOB];
    act(() => tell("listening"));
    const before = terminal.done.length;
    await user.click(inBar().getByRole("button", { name: "Hang up" }));
    await waitFor(() => expect(banner()).toBeEmptyDOMElement());
    expect(media.live).toBeNull();
    expect(sockets[0].closed).toBe(true);
    expect(terminal.done).toHaveLength(before);
  });

  it("keeps me in sight while I hang up, no longer in the call", async () => {
    const { tellWithoutMe } = await elsewhere();
    await user.click(inBar().getByRole("button", { name: "Hang up" }));
    act(() => tellWithoutMe("listening"));
    expect(inBar().getByRole("img", { name: "Alice Martin" })).toBeInTheDocument();
    expect(bar()).toHaveTextContent("Hanging up…");
  });

  it("tells through whose account the voices go", async () => {
    await elsewhere({ mine: false, launched_by: BOB });
    await user.hover(inBar().getByRole("img", { name: "Whose account the call uses" }));
    expect(screen.getByRole("tooltip")).toHaveTextContent(
      "Your voice goes to Anthropic through Bob Leroy's Claude account.What you ask runs with Bob's rights.",
    );
  });

  it("leads to the terminal when Claude waits for an answer, unfolded", async () => {
    const { tell, room } = await inCall();
    await user.click(screen.getByRole("button", { name: "Hide Claude" }));
    await goTo("#/runs/1");
    expect(inBar().queryByRole("button", { name: "Answer in the room" })).not.toBeInTheDocument();
    act(() => tell("waiting"));
    expect(bar()).toHaveAttribute("data-waiting", "true");
    expect(bar()).toHaveTextContent("Waiting for you");
    await user.click(inBar().getByRole("button", { name: "Answer in the room" }));
    expect(await screen.findByRole("textbox", { name: "Terminal" })).toHaveAttribute("data-session", room.id);
  });
});

describe("a link that would replace the page of PDO", () => {
  const click = (href: string, extra: Partial<HTMLAnchorElement> = {}) => {
    const link = Object.assign(document.createElement("a"), { href, ...extra });
    document.body.append(link);
    const click = new MouseEvent("click", { bubbles: true, cancelable: true });
    link.dispatchEvent(click);
    link.remove();
    return click.defaultPrevented;
  };

  it("opens in another tab during a call, which goes on", async () => {
    const open = vi.fn();
    vi.stubGlobal("open", open);
    const { tell } = await elsewhere();
    expect(click("/runs/1/review")).toBe(true);
    expect(open).toHaveBeenCalledWith(`${window.location.origin}/runs/1/review`, "_blank", "noopener");
    // These leave the page where it is.
    expect(click("#/runs/2")).toBe(false);
    expect(click("/runs/1/review", { target: "_blank" })).toBe(false);
    expect(click("/file", { download: "file" })).toBe(false);
    expect(open).toHaveBeenCalledTimes(1);

    await user.click(inBar().getByRole("button", { name: "Hang up" }));
    act(() => tell("ended"));
    await waitFor(() => expect(banner()).toBeEmptyDOMElement());
    expect(click("/runs/1/review")).toBe(false);
  });
});

describe("what Claude shows meanwhile", () => {
  const signal = () => inBar().queryByRole("button", { name: "Claude is showing something" });

  it("is told until I come back to the Room", async () => {
    const { api, room } = await elsewhere({ screen: page(5) });
    expect(signal()).not.toBeInTheDocument();
    api.tell({ type: "screen", room: "pdo-hosted-9", revision: 7 });
    expect(signal()).not.toBeInTheDocument();
    api.change(room.id, { screen: page(6) });
    api.tell({ type: "screen", room: room.id, revision: 6 });
    await user.click(signal()!);
    expect(await screen.findByRole("region", { name: "Shared screen" })).toHaveTextContent("Map");
    await goTo("#/runs/1");
    await act(async () => api.opened.at(-1)!.to("ouvert"));
    expect(signal()).not.toBeInTheDocument();
  });

  it("is no longer told once Claude took it away", async () => {
    const { api, room } = await elsewhere();
    api.tell({ type: "screen", room: room.id, revision: 6 });
    expect(signal()).toBeInTheDocument();
    api.tell({ type: "screen", room: room.id, revision: null });
    expect(signal()).not.toBeInTheDocument();
  });

  it("is found again after a cut, and when it came while I looked at another Room", async () => {
    const { api, room } = await inCall();
    const other = api.add("Release planning");
    await goTo(PAGE + other.id);
    api.change(room.id, { screen: page(6) });
    await goTo("#/runs/1");
    expect(signal()).not.toBeInTheDocument();
    await act(async () => api.opened.at(-1)!.to("ouvert"));
    expect(signal()).toBeInTheDocument();
  });

  it("listens only during a call, on another screen", async () => {
    const { api, tell } = await elsewhere();
    expect(api.opened.filter((s) => !s.closed)).toHaveLength(1);
    await user.click(inBar().getByRole("button", { name: "Hang up" }));
    act(() => tell("ended"));
    await waitFor(() => expect(banner()).toBeEmptyDOMElement());
    expect(api.opened.filter((s) => !s.closed)).toEqual([]);
  });
});

describe("a call that goes wrong while I am elsewhere", () => {
  it("is told in a toast, which leads to the Room", async () => {
    const { sockets, room } = await elsewhere();
    act(() => sockets[0].to("hors_ligne"));
    expect(banner()).toBeEmptyDOMElement();
    expect(toasts).toMatchObject([{ kind: "error", title: "The call was cut", actionLabel: "Open the room" }]);
    act(() => toasts[0].onAction!());
    expect(window.location.hash).toBe(PAGE + room.id);
    expect(await screen.findByText("The call was cut")).toBeInTheDocument();
    expect(toasts).toHaveLength(1);
  });

  it("is told by the page alone when it shows the Room", async () => {
    const { sockets } = await inCall();
    act(() => sockets[0].to("hors_ligne"));
    expect(screen.getByText("The call was cut")).toBeInTheDocument();
    await goTo("#/runs/1");
    expect(toasts).toEqual([]);
  });

  it("is still told when I called in another Room at once", async () => {
    const { api, terminal, sockets, room } = await inCall();
    const other = api.add("Release planning");
    await goTo(PAGE + other.id);
    api.tell({ type: "rooms" });
    await user.click(await screen.findByRole("button", { name: "Call" }));
    terminal.failure = "Claude's terminal does not answer.";
    await user.click(screen.getByRole("button", { name: "Hang up and call here" }));
    await waitFor(() => expect(sockets).toHaveLength(2));
    expect(toasts).toMatchObject([{ title: "You left the call, Claude did not" }]);
    await goTo(PAGE + room.id);
    expect(await screen.findByText("You left the call, Claude did not")).toBeInTheDocument();
  });
});
