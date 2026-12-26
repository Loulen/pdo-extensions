import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type Room } from "../api";
import RoomPage from "../RoomPage";
import { FakeApi } from "../test/fakeApi";
import { BOB, ME, fakeCall } from "../test/fakeCall";

const user = userEvent.setup();

async function open(api: FakeApi, room: Room, fake = fakeCall()) {
  function Page() {
    const [path, setPath] = useState(room.id);
    return <RoomPage api={api} call={fake.call} context={{ path }} navigate={setPath} />;
  }
  const page = render(<Page />);
  await screen.findByRole("region", { name: "Call" });
  return { ...fake, page };
}

const list = () => screen.getByRole("navigation", { name: "Rooms" });
const button = (name: string) => screen.getByRole("button", { name });
const card = () => screen.getByRole("region", { name: "In call" });
const participants = () => screen.getByRole("list", { name: "In the call of Release planning" });

/** In the call of « Release planning », Claude listening. */
async function inCall() {
  const api = new FakeApi();
  const room = api.add("Release planning");
  const scene = await open(api, room);
  await user.click(button("Call"));
  await waitFor(() => expect(scene.sockets).toHaveLength(1));
  await act(async () => scene.join());
  act(() => scene.tell("listening"));
  return { ...scene, api, room };
}

describe("calling Claude", () => {
  it("opens my microphone, joins, then calls Claude in its terminal", async () => {
    const { media, terminal, sockets, room, tell } = await inCall();
    expect(sockets[0].path).toBe(`/call/${room.id}`);
    expect(terminal.done).toEqual([`call ${room.id}`]);
    expect(within(participants()).getByRole("button")).toHaveTextContent("ClaudeListening");
    expect(participants()).toHaveTextContent("Alice MartinYou");
    expect(card()).toHaveTextContent("pdo-extensions / Release planning");
    expect(card()).toHaveTextContent("Microphone on");
    expect(screen.queryByRole("button", { name: "Call" })).not.toBeInTheDocument();

    // Both ways.
    media.live!.said(new Uint8Array([1, 2]).buffer);
    expect(sockets[0].bytes).toEqual([new Uint8Array([1, 2])]);
    act(() => sockets[0].deliver(new Uint8Array([3, 4]).buffer));
    expect(media.played).toEqual([new Uint8Array([3, 4]).buffer]);
    act(() => tell("speaking", { talking: true }));
    expect(participants()).toHaveTextContent("ClaudeSpeaking");
    expect(card()).toHaveTextContent("Talking");
  });

  it("does not call a Claude that is in the call already", async () => {
    const api = new FakeApi();
    const { join, sockets, terminal } = await open(api, api.add("Release planning"));
    await user.click(button("Call"));
    await waitFor(() => expect(sockets).toHaveLength(1));
    await act(async () => join("listening"));
    expect(terminal.done).toEqual([]);
  });

  it("says why Claude was not called, and calls it again", async () => {
    const api = new FakeApi();
    const { join, tell, say, sockets, terminal } = await open(api, api.add("Release planning"));
    terminal.failure = "Ask a Maintainer.";
    await user.click(button("Call"));
    await waitFor(() => expect(sockets).toHaveLength(1));
    await act(async () => join());
    expect(await screen.findByText("Claude is not in the call")).toBeInTheDocument();
    expect(screen.getByText("Ask a Maintainer.")).toBeInTheDocument();
    expect(sockets[0].sent.at(-1)).toEqual({ type: "not_called" });
    act(() => tell("ended"));
    expect(participants()).toHaveTextContent("ClaudeCall ended");
    terminal.failure = null;
    await user.click(button("Call Claude again"));
    // The daemon asks one page only, if two ask.
    expect(sockets[0].sent.at(-1)).toEqual({ type: "call_claude" });
    expect(terminal.done).toHaveLength(1);
    await act(async () => say({ type: "call_claude" }));
    expect(terminal.done).toHaveLength(2);
    expect(screen.queryByText("Claude is not in the call")).not.toBeInTheDocument();
    act(() => tell("listening"));
    expect(screen.queryByRole("button", { name: "Call Claude again" })).not.toBeInTheDocument();
  });

  it("offers to call Claude again when its call ends by itself", async () => {
    const { tell, say, terminal, room } = await inCall();
    act(() => tell("ended"));
    expect(participants()).toHaveTextContent("ClaudeCall ended");
    await user.click(button("Call Claude again"));
    await act(async () => say({ type: "call_claude" }));
    expect(terminal.done).toEqual([`call ${room.id}`, `call ${room.id}`]);
  });

  it("shows that Claude waits for an approval, and leads to its terminal", async () => {
    const { tell } = await inCall();
    act(() => tell("waiting"));
    expect(participants()).toHaveTextContent("ClaudeWaiting for you");
    await user.click(button("Hide Claude"));
    expect(screen.queryByRole("textbox", { name: "Terminal" })).not.toBeInTheDocument();
    await user.click(within(participants()).getByRole("button"));
    expect(screen.getByRole("textbox", { name: "Terminal" })).toBeInTheDocument();
  });

  it("mutes my microphone, on my card and in the list", async () => {
    const { media, sockets, tell } = await inCall();
    await user.click(button("Mute"));
    expect(media.live!.muted).toBe(true);
    expect(sockets[0].sent.at(-1)).toEqual({ type: "mute", muted: true });
    act(() => tell("listening", { muted: true }));
    expect(card()).toHaveTextContent("Muted");
    expect(within(participants()).getByRole("img", { name: "Muted" })).toBeInTheDocument();
    await user.click(button("Unmute"));
    expect(media.live!.muted).toBe(false);
    expect(sockets[0].sent.at(-1)).toEqual({ type: "mute", muted: false });
  });

  it("mutes my microphone from the start, when I ask while it opens", async () => {
    const api = new FakeApi();
    const fake = fakeCall();
    let answer = () => {};
    fake.media.asked = new Promise((done) => (answer = done));
    await open(api, api.add("Release planning"), fake);
    await user.click(button("Call"));
    await user.click(button("Mute"));
    await act(async () => answer());
    expect(fake.media.live!.muted).toBe(true);
    await act(async () => fake.join());
    expect(fake.sockets[0].sent).toContainEqual({ type: "mute", muted: true });
  });

  it("drops my voice rather than send it late, and says what it hears", async () => {
    const { media, sockets } = await inCall();
    const frames = (count: number) => {
      for (let i = 0; i < count; i++) media.live!.said(new ArrayBuffer(2));
      return sockets[0].bytes.length;
    };
    expect(frames(60)).toBe(50);
    act(() => sockets[0].deliver({ type: "heard", frames: 40 }));
    expect(frames(60)).toBe(90);
    act(() => {
      for (let i = 0; i < 10; i++) sockets[0].deliver(new ArrayBuffer(2));
    });
    expect(sockets[0].sent.at(-1)).toEqual({ type: "heard", frames: 10 });
  });

  it("keeps my call in sight when the list is folded", async () => {
    const { terminal, room } = await inCall();
    await user.click(button("Hide the rooms"));
    const rail = within(screen.getByTestId("room-rail-left"));
    expect(rail.getByRole("img", { name: "Alice Martin" })).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Mute" })).toBeInTheDocument();
    await user.click(rail.getByRole("button", { name: "Hang up" }));
    await waitFor(() => expect(terminal.done.at(-1)).toBe(`hang up ${room.id}, microphone off`));
  });
});

describe("hanging up", () => {
  it("gives the microphone back first, then has Claude leave", async () => {
    const { media, terminal, sockets, tell, room } = await inCall();
    await user.click(button("Hang up"));
    expect(media.live).toBeNull();
    expect(terminal.done.at(-1)).toBe(`hang up ${room.id}, microphone off`);
    expect(card()).toHaveTextContent("Hanging up…");
    expect(sockets[0].closed).toBe(false);
    act(() => tell("ended"));
    await waitFor(() => expect(button("Call")).toBeInTheDocument());
    expect(sockets[0].closed).toBe(true);
    expect(screen.queryByRole("region", { name: "In call" })).not.toBeInTheDocument();
  });

  it("gives it back even when the keys do not go, and says how to end Claude's call", async () => {
    const { media, terminal, sockets } = await inCall();
    terminal.failure = "Claude's terminal does not answer.";
    await user.click(button("Hang up"));
    expect(media.live).toBeNull();
    expect(await screen.findByText("You left the call, Claude did not")).toBeInTheDocument();
    expect(screen.getByText(/press Ctrl\+X then H/)).toBeInTheDocument();
    expect(sockets[0].closed).toBe(true);
  });

  it("does not happen when I leave the page", async () => {
    const { page, media, terminal, sockets, room } = await inCall();
    page.unmount();
    expect(media.live).not.toBeNull();
    expect(terminal.done).toEqual([`call ${room.id}`]);
    expect(sockets[0].closed).toBe(false);
  });

  it("stops everything when the call is cut, or over", async () => {
    const cut = await inCall();
    act(() => cut.sockets[0].to("hors_ligne"));
    expect(screen.getByText("The call was cut")).toBeInTheDocument();
    expect(cut.media.live).toBeNull();
    // Claude does not stay there with nobody.
    expect(cut.terminal.done.at(-1)).toBe(`hang up ${cut.room.id}, microphone off`);
    cut.page.unmount();

    const over = await inCall();
    act(() => over.over("This room was terminated."));
    expect(screen.getByText("This room was terminated.")).toBeInTheDocument();
    expect(over.media.live).toBeNull();
    expect(over.terminal.done).toHaveLength(1);
  });
});

describe("a call that does not go as asked", () => {
  it("has Claude leave when the microphone stops, and says so", async () => {
    const { media, terminal, tell, room } = await inCall();
    act(() => media.live!.lost());
    expect(media.live).toBeNull();
    await waitFor(() => expect(terminal.done.at(-1)).toBe(`hang up ${room.id}, microphone off`));
    act(() => tell("ended"));
    expect(await screen.findByText("The microphone stopped")).toBeInTheDocument();
  });

  it("says why Room refused it, and not that the connection was lost", async () => {
    const api = new FakeApi();
    const { sockets, refusal, media, terminal } = await open(api, api.add("Release planning"));
    refusal.error = new ApiError("Your role does not allow taking control of a session.", "operation_refused");
    await user.click(button("Call"));
    expect(await screen.findByText("You are not in the call")).toBeInTheDocument();
    expect(screen.getByText(refusal.error.message)).toBeInTheDocument();
    expect(media.live).toBeNull();
    expect(sockets).toEqual([]);
    expect(terminal.done).toEqual([]);
  });

  it.each([
    ["PDO answers, so something refuses the socket", null, "The call did not open", /^PDO answers, but the connection that carries the sound is refused/],
    ["Room says why", new ApiError("This room is terminated.", "terminated"), "You are not in the call", "This room is terminated."],
    ["PDO is gone", new TypeError("Failed to fetch"), "The call was cut", "The connection to PDO was lost. Call again."],
  ])("asks again why the socket did not open: %s", async (_, error, title, text) => {
    const api = new FakeApi();
    const { sockets, refusal, media } = await open(api, api.add("Release planning"));
    await user.click(button("Call"));
    await waitFor(() => expect(sockets).toHaveLength(1));
    refusal.error = error;
    await act(async () => sockets[0].to("hors_ligne"));
    expect(screen.getByText(title)).toBeInTheDocument();
    expect(screen.getByText(text)).toBeInTheDocument();
    expect(media.live).toBeNull();
  });

  it("warns when I hang up on a Claude that was still joining", async () => {
    const { tell, terminal, sockets } = await inCall();
    act(() => tell("joining"));
    // The waits of the call pass in no time; those of the test do not.
    const real = globalThis.setTimeout;
    vi.stubGlobal("setTimeout", (run: () => void, ms = 0) => real(run, [2500, 4000].includes(ms) ? 50 : ms));
    await user.click(button("Hang up"));
    expect(await screen.findByText(/^Claude was still joining/)).toBeInTheDocument();
    vi.unstubAllGlobals();
    expect(terminal.done).toHaveLength(2);
    expect(sockets[0].closed).toBe(true);
  });
});

describe("what stands in the way", () => {
  it("explains that the microphone takes HTTPS or localhost", async () => {
    const api = new FakeApi();
    const fake = fakeCall();
    fake.media.allowed = false;
    await open(api, api.add("Release planning"), fake);
    expect(screen.getByText("The microphone needs HTTPS or localhost")).toBeInTheDocument();
    expect(screen.getByText(/^This page is open at http:\/\/localhost/)).toBeInTheDocument();
    expect(button("Call")).toHaveAttribute("aria-disabled", "true");
  });

  it.each([
    ["refused", "Your browser refuses the microphone to this page"],
    ["missing", "No microphone on this machine"],
    ["busy", "The microphone did not start"],
  ] as const)("explains a microphone that is %s", async (problem, title) => {
    const api = new FakeApi();
    const fake = fakeCall();
    fake.media.problem = problem;
    await open(api, api.add("Release planning"), fake);
    await user.click(button("Call"));
    expect(await screen.findByText(title)).toBeInTheDocument();
    expect(fake.sockets).toEqual([]);
    expect(button("Call")).toBeEnabled();
    await user.click(button("Dismiss"));
    expect(screen.queryByText(title)).not.toBeInTheDocument();
  });

  it("says that the setting for spoken requests is off, or reminds of it", async () => {
    const api = new FakeApi();
    const room = api.add("Release planning", { voice_requests: "off" });
    await open(api, room);
    expect(screen.getByText("Claude refuses spoken requests: “Voice requests while locked” is off")).toBeInTheDocument();
    expect(screen.getByText(/^Type \/config in the terminal and turn on/)).toBeInTheDocument();
    for (const [voice_requests, shown] of [
      ["on", false],
      ["unknown", true],
    ] as const) {
      api.change(room.id, { voice_requests });
      act(() => api.socket.deliver({ type: "rooms" }));
      await waitFor(() => expect(screen.queryByText(/“Voice requests while locked” is off/)).not.toBeInTheDocument());
      await waitFor(() => expect(!!screen.queryByText("If Claude refuses spoken requests")).toBe(shown));
    }
    await user.click(button("Dismiss"));
    expect(screen.queryByText("If Claude refuses spoken requests")).not.toBeInTheDocument();
  });

  it("tells a Reader why they can neither talk nor listen", async () => {
    const api = new FakeApi();
    const refusals = { call: "Your role in this project (Reader) does not allow taking control of a session.", terminate: null, relaunch: null, delete: null };
    await open(api, api.add("Release planning", { refusals, call: { claude: "listening", paused_by: null, participants: [BOB] } }));
    const panel = within(list()).getByRole("region", { name: "Call" });
    expect(panel).toHaveTextContent("does not allow taking control of a session. You can neither talk nor listen.");
    expect(button("Join call")).toHaveAttribute("aria-disabled", "true");
    expect(participants()).toHaveTextContent("Bob Leroy");
    expect(participants()).not.toHaveTextContent("You");
  });
});

describe("calling in another room", () => {
  /** In the call of « Release planning », « Canvas bugs » on screen, and Call clicked there. */
  async function callThere() {
    const scene = await inCall();
    const other = scene.api.add("Canvas bugs");
    act(() => scene.api.socket.deliver({ type: "rooms" }));
    await user.click(await within(list()).findByRole("button", { name: "Canvas bugs" }));
    // My call stays in sight, Call just above it.
    expect(card()).toHaveTextContent("Release planning");
    await user.click(button("Call"));
    return { ...scene, other };
  }
  const dialog = () => screen.getByRole("dialog", { name: "Hang up “Release planning”?" });

  it("changes nothing until I confirm", async () => {
    const { sockets, media, terminal } = await callThere();
    expect(dialog()).toHaveTextContent("You can be in one call at a time. Claude leaves that one with you.");
    await user.click(within(dialog()).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(card()).toHaveTextContent("Release planning");
    expect(media.live).not.toBeNull();
    expect(terminal.done).toHaveLength(1);
    expect(sockets).toHaveLength(1);
  });

  it("hangs up the first one, then calls", async () => {
    const { sockets, tell, join, terminal, room, other } = await callThere();
    await user.click(within(dialog()).getByRole("button", { name: "Hang up and call here" }));
    expect(terminal.done.at(-1)).toBe(`hang up ${room.id}, microphone off`);
    expect(sockets).toHaveLength(1);
    act(() => tell("ended"));
    await waitFor(() => expect(sockets).toHaveLength(2));
    expect(sockets[0].closed).toBe(true);
    expect(sockets[1].path).toBe(`/call/${other.id}`);
    await act(async () => join());
    expect(terminal.done.at(-1)).toBe(`call ${other.id}`);
    expect(card()).toHaveTextContent("Canvas bugs");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("names who stays", async () => {
    const { sockets } = await callThere();
    const people = (...names: string[]) => [ME, ...names.map((name, i) => ({ ...ME, id: `other-${i}`, name }))];
    act(() => sockets[0].deliver({ type: "call", call: { claude: "listening", paused_by: null, participants: people("Bob Leroy") } }));
    expect(dialog()).toHaveTextContent("Bob stays in it with Claude.");
    act(() => sockets[0].deliver({ type: "call", call: { claude: "listening", paused_by: null, participants: people("Bob Leroy", "Chloé Petit") } }));
    expect(dialog()).toHaveTextContent("Bob and Chloé stay in it with Claude.");
  });

  it("leaves Claude to who stays in the first one", async () => {
    const { sockets, tell, terminal, around, other } = await callThere();
    around.others = [BOB];
    act(() => tell("listening"));
    const before = terminal.done.length;
    await user.click(within(dialog()).getByRole("button", { name: "Hang up and call here" }));
    await waitFor(() => expect(sockets).toHaveLength(2));
    expect(sockets[0].closed).toBe(true);
    expect(sockets[1].path).toBe(`/call/${other.id}`);
    expect(terminal.done).toHaveLength(before);
  });

  it("asks nothing more once the first call is over", async () => {
    const { sockets, media } = await callThere();
    act(() => sockets[0].to("hors_ligne"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(media.live).toBeNull();
    await user.click(button("Call"));
    await waitFor(() => expect(sockets).toHaveLength(2));
  });

  it("waits while I am hanging up", async () => {
    const { tell } = await inCall().then(async (scene) => {
      scene.api.add("Canvas bugs");
      act(() => scene.api.socket.deliver({ type: "rooms" }));
      await user.click(await within(list()).findByRole("button", { name: "Canvas bugs" }));
      return scene;
    });
    await user.click(button("Hang up"));
    await user.hover(button("Call"));
    expect(screen.getByRole("tooltip")).toHaveTextContent("You are hanging up “Release planning”.");
    act(() => tell("ended"));
    await waitFor(() => expect(button("Call")).not.toHaveAttribute("aria-disabled", "true"));
  });
});

describe("with several people", () => {
  /** In the call of « Release planning » with Bob, who called Claude. */
  async function withBob(claude: "joining" | "listening" = "listening") {
    const api = new FakeApi();
    const launched_by = { actor: BOB.actor, name: BOB.name, avatar_url: null };
    const room = api.add("Release planning", { mine: false, launched_by, call: { claude, paused_by: null, participants: [BOB] } });
    const fake = fakeCall();
    fake.around.others = [BOB];
    const scene = await open(api, room, fake);
    const before = within(list()).getByRole("region", { name: "Call" }).textContent;
    await user.click(button("Join call"));
    await waitFor(() => expect(scene.sockets).toHaveLength(1));
    await act(async () => scene.join(claude));
    return { ...scene, api, room, before };
  }

  it("says whose account hears me before I join, and does not call Claude again", async () => {
    const { before, terminal } = await withBob("joining");
    expect(before).toContain("Your voice goes to Anthropic through Bob Leroy's Claude account. What you ask runs with Bob's rights.");
    expect(terminal.done).toEqual([]);
    expect(within(participants()).getAllByRole("listitem").map((line) => line.textContent)).toEqual(["ClaudeJoining…", "BLBob Leroy", "AMAlice MartinYou"]);
  });

  it("shows who is muted, without muting me", async () => {
    const { around, tell } = await withBob();
    around.others = [{ ...BOB, muted: true }];
    act(() => tell("listening"));
    const [, bob, me] = within(participants()).getAllByRole("listitem");
    expect(within(bob).getByRole("img", { name: "Muted" })).toBeInTheDocument();
    expect(within(me).queryByRole("img", { name: "Muted" })).not.toBeInTheDocument();
    expect(card()).toHaveTextContent("Microphone on");
  });

  it("puts Claude on pause for everyone, and says who did", async () => {
    const { around, tell, sockets } = await withBob();
    expect(button("Pause Claude")).toHaveAttribute("aria-pressed", "false");
    await user.click(button("Pause Claude"));
    expect(sockets[0].sent.at(-1)).toEqual({ type: "pause", paused: true });
    around.paused_by = BOB;
    act(() => tell("listening"));
    expect(participants()).toHaveTextContent("ClaudePaused by Bob");
    expect(button("Resume Claude")).toHaveAttribute("aria-pressed", "true");
    await user.hover(button("Resume Claude"));
    expect(screen.getByRole("tooltip")).toHaveTextContent("Paused by Bob, for the whole room: Claude hears nobody.");
    // What needs somebody comes first.
    act(() => tell("waiting"));
    expect(participants()).toHaveTextContent("ClaudeWaiting for you");
    // From the folded list too.
    await user.click(button("Hide the rooms"));
    await user.click(within(screen.getByTestId("room-rail-left")).getByRole("button", { name: "Resume Claude" }));
    expect(sockets[0].sent.at(-1)).toEqual({ type: "pause", paused: false });
  });

  it("leaves Claude with those who stay", async () => {
    const { media, terminal, sockets, api, room } = await withBob();
    await user.click(button("Hang up"));
    expect(media.live).toBeNull();
    expect(sockets[0].sent.at(-1)).toEqual({ type: "leaving" });
    await waitFor(() => expect(sockets[0].closed).toBe(true));
    expect(terminal.done).toEqual([]);
    act(() => api.socket.deliver({ type: "call", room: room.id, call: { claude: "listening", paused_by: null, participants: [BOB] } }));
    expect(button("Join call")).toBeInTheDocument();
  });

  it("ends the call of Claude when they left just before me", async () => {
    const { terminal, around, tellWithoutMe, room } = await withBob();
    around.others = [];
    await user.click(button("Hang up"));
    await waitFor(() => expect(terminal.done).toEqual([`hang up ${room.id}, microphone off`]));
    expect(card()).toHaveTextContent("Alice MartinHanging up…");
    act(() => tellWithoutMe("ended"));
    await waitFor(() => expect(screen.queryByRole("region", { name: "In call" })).not.toBeInTheDocument());
  });
});

describe("a call of Claude left open", () => {
  const left = { claude: "listening", paused_by: null, participants: [] } as const;

  it("is ended from the page, or joined", async () => {
    const api = new FakeApi();
    const room = api.add("Release planning", { call: { ...left, participants: [] } });
    const { terminal, join, sockets } = await open(api, room);
    expect(participants()).toHaveTextContent("ClaudeListening");
    await user.click(button("End Claude's call"));
    expect(terminal.done).toEqual([`hang up ${room.id}, microphone off`]);
    expect(button("Ending…")).toBeDisabled();
    act(() => api.socket.deliver({ type: "call", room: room.id, call: null }));
    expect(screen.queryByRole("button", { name: "Ending…" })).not.toBeInTheDocument();

    act(() => api.socket.deliver({ type: "call", room: room.id, call: left }));
    await waitFor(() => expect(button("Join call")).toBeEnabled(), { timeout: 4000 });
    await user.click(button("Join call"));
    await waitFor(() => expect(sockets).toHaveLength(1));
    await act(async () => join("listening"));
    expect(terminal.done).toHaveLength(1);
  });

  it("says how to end it by hand when its terminal does not answer", async () => {
    const api = new FakeApi();
    const { terminal } = await open(api, api.add("Release planning", { call: { ...left, participants: [] } }));
    terminal.failure = "Claude's terminal does not answer.";
    await user.click(button("End Claude's call"));
    expect(await screen.findByText("Claude's call is still open")).toBeInTheDocument();
    expect(screen.getByText(/press Ctrl\+X then H/)).toBeInTheDocument();
    expect(button("End Claude's call")).toBeEnabled();
  });
});
