import { afterEach, describe, expect, it, vi } from "vitest";
import { sockets } from "../test/extensionUi";
import type { FakeSocket } from "../test/fakeSocket";
import { claudeTerminal } from "./terminal";

const bytes = (text: string) => new Uint8Array(new TextEncoder().encode(text)).buffer;
const later = () => new Promise((done) => setTimeout(done, 5));

/** Claude Code behind the core's terminal socket: it draws what is typed on its
 *  prompt as tmux does, only the cells that change. */
class Claude {
  readonly socket: FakeSocket;
  typed = "";
  keys = "";
  submitted: string[] = [];
  /** What its screen shows in place of the prompt. */
  dialog: string | null = null;
  suggestion = "";
  /** What tmux draws beside a window narrower than the screen. */
  beside = "";
  /** It takes the keys and shows nothing. */
  frozen = false;

  constructor(socket: FakeSocket) {
    this.socket = socket;
    socket.onBytes = (typed) => this.press(new TextDecoder().decode(typed));
  }

  draw() {
    const prompt = this.typed.replaceAll(" ", "\x1b[C");
    const ghost = this.typed ? "" : `\x1b[2m${this.suggestion}\x1b[0m\x1b[3;3H`;
    const row = this.dialog ?? `❯\u00a0${prompt}${ghost}`;
    const beside = this.beside && `\x1b7\x1b[3;59H${this.beside}\x1b8`;
    this.socket.deliver(bytes(`\x1b[H\x1b[2J──────\x1b[3;1H${row}${beside}`));
  }

  private press(keys: string) {
    this.keys += keys;
    if (keys === "\r") {
      this.submitted.push(this.dialog ?? this.typed);
      this.typed = "";
    } else if (this.dialog === null) {
      for (const key of keys) this.typed = key === "\x7f" ? this.typed.slice(0, -1) : this.typed + key;
    }
    if (!this.frozen) this.draw();
  }
}

/** Starts a call on a Claude `prepared` so, whose terminal opens with `role`. */
async function start(prepare: (claude: Claude) => void = () => {}, role: object = { role: "solo" }) {
  const over = new AbortController();
  const done = claudeTerminal.startCall("s1", over.signal).then(
    () => "started",
    (e: Error) => e.message,
  );
  const claude = new Claude(sockets.at(-1)!);
  prepare(claude);
  claude.socket.to("ouvert");
  claude.socket.deliver({ type: "role", ...role });
  await later();
  claude.draw();
  return { claude, done, over };
}

/** The waits of the module pass in no time; the screen's own work does not. */
function impatient() {
  const real = globalThis.setTimeout;
  vi.stubGlobal("setTimeout", (run: () => void, ms = 0) => real(run, ms / 25));
}

afterEach(() => vi.unstubAllGlobals());

describe("Claude's terminal", () => {
  it("sends Enter once the command is read back on the prompt, as this browser", async () => {
    localStorage.setItem("pdo.poste", "abc_123");
    const { claude, done } = await start((c) => (c.suggestion = "show me the story"));
    expect(await done).toBe("started");
    expect(claude.submitted).toEqual(["/voice call"]);
    expect(claude.socket.path).toBe("/sessions/s1/pty?poste=abc_123");
    expect(claude.socket.sent).toEqual([{ type: "resize", cols: 120, rows: 40 }]);
    expect(claude.socket.closed).toBe(true);
  });

  it("never sends Enter to an approval", async () => {
    impatient();
    const { claude, done } = await start((c) => (c.dialog = "❯ 1. Yes"));
    expect(await done).toMatch(/^Claude's prompt already has text/);
    expect(claude.keys).toBe("");
  });

  it("never sends Enter when an approval comes in the way of the command", async () => {
    impatient();
    const { claude, done } = await start((c) => {
      const press = c.socket.onBytes;
      c.socket.onBytes = (typed) => {
        c.dialog = "❯ 1. Yes";
        press(typed);
      };
    });
    expect(await done).toContain("it was not sent");
    expect(claude.submitted).toEqual([]);
    expect(claude.keys).not.toContain("\r");
  });

  it("does not send a command it does not see, and erases it", async () => {
    impatient();
    const { claude, done } = await start();
    claude.frozen = true;
    expect(await done).toContain("it was not sent");
    expect(claude.submitted).toEqual([]);
    expect(claude.typed).toBe("");
  });

  it("leaves alone what somebody was typing", async () => {
    impatient();
    const { claude, done } = await start((c) => (c.typed = "half a sentence"));
    expect(await done).toMatch(/^Claude's prompt already has text/);
    expect(claude.keys).toBe("");
  });

  it("takes control from another browser", async () => {
    const { claude, done } = await start(undefined, { role: "spectator", pilot: { cols: 80, rows: 24 } });
    await vi.waitFor(() => expect(claude.socket.sent).toContainEqual({ type: "take_control" }));
    expect(claude.keys).toBe("");
    claude.socket.deliver({ type: "role", role: "pilot", spectators: 1 });
    expect(await done).toBe("started");
  });

  it.each(["│", "│·········"])("reads the prompt of a window narrower than its screen (%s)", async (beside) => {
    const { claude, done } = await start((c) => (c.beside = beside));
    expect(await done).toBe("started");
    expect(claude.submitted).toEqual(["/voice call"]);
  });

  it("says why it cannot take control", async () => {
    const forbidden = await start(undefined, { role: "solo", read_only: "Ask a Maintainer." });
    expect(await forbidden.done).toBe("Ask a Maintainer.");
    impatient();
    const { claude, done } = await start(undefined, { role: "spectator", pilot: { cols: 80, rows: 24 } });
    expect(await done).toMatch(/^Another browser controls Claude's terminal/);
    expect(claude.keys).toBe("");
  });

  it("says why it did not open", async () => {
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify({ sentence: "You may not read this session." }), { status: 403 }));
    const done = claudeTerminal.startCall("s1", new AbortController().signal).catch((e: Error) => e.message);
    sockets[0].to("hors_ligne");
    expect(await done).toBe("You may not read this session.");
  });

  it("types nothing more once I hung up", async () => {
    const over = new AbortController();
    const done = claudeTerminal.startCall("s1", over.signal).catch((e: Error) => e.name);
    const claude = new Claude(sockets[0]);
    claude.socket.to("ouvert");
    claude.socket.deliver({ type: "role", role: "solo" });
    await later();
    over.abort();
    expect(await done).toBe("AbortError");
    expect(claude.keys).toBe("");
  });

  it("hangs up by keys that answer nothing", async () => {
    const done = claudeTerminal.endCall("s1");
    const claude = new Claude(sockets[0]);
    claude.dialog = "❯ 1. Yes";
    claude.socket.to("ouvert");
    claude.socket.deliver({ type: "role", role: "pilot", spectators: 0 });
    await done;
    expect(claude.keys).toBe("\x18h");
    expect(claude.socket.closed).toBe(true);
  });
});
