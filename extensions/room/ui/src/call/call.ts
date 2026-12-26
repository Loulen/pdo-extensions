// The call of this tab: its microphone, its socket and its sound. It lives here,
// outside every component, so that what shows it (the page, a bar on the other
// screens) may come and go. One call at a time.
import { openProbedSocket, type ProbedSocket } from "@pdo/extension-ui";
import { ApiError, callSocketPath, type Call, type Participant, type Room } from "../api";
import { MicrophoneError, browserMedia, type Media, type MicrophoneProblem, type Sound } from "./media";
import { TerminalError, claudeTerminal, type ClaudeTerminal } from "./terminal";

/** What the call goes through; a test gives fake ones. */
export interface CallMeans {
  media: Media;
  terminal: ClaudeTerminal;
  openSocket: (path: string) => ProbedSocket;
  /** The path of the socket of a Room's call; it fails with why I may not join. */
  socketPath: (room: string) => Promise<string>;
}

/** The daemon says something every two seconds: silent longer, it is gone. */
const SILENCE = 6000;

/** How many frames may be on their way, and every how many the daemon is told
 *  what was heard: `src/http.rs` has the same. */
const AHEAD = 50;
const HEARD = 10;

/** While it leaves, the page says it is still there, in ms: it sends no sound. */
const STILL_HERE = 2000;

/** How long Claude may take to leave once told, and to be there once called, in ms. */
const LEAVES = 2500;
const JOINS = 4000;
/** How long the daemon may take to say whether I leave last, in ms. */
const ANSWERS = 2000;

export interface CurrentCall {
  room: Pick<Room, "id" | "name" | "project_name" | "mine" | "launched_by">;
  /** `leaving`: the microphone is off, Claude is being told. */
  phase: "starting" | "in" | "leaving";
  /** My id among the Participants, once I am one. */
  me: string | null;
  /** What the call last said of me: I am no longer there while I leave. */
  myself: Participant | null;
  muted: boolean;
  call: Call | null;
}

/** Why a call did not go as asked. */
export interface CallNotice {
  room: string;
  title: string;
  text: string;
}

export interface CallState {
  current: CurrentCall | null;
  notice: CallNotice | null;
}

/** What the browser is asked for, and what to do when it says no. */
export function microphoneNotice(problem: MicrophoneProblem): Omit<CallNotice, "room"> {
  const { origin, port } = window.location;
  switch (problem) {
    case "insecure":
      return {
        title: "The microphone needs HTTPS or localhost",
        text: `This page is open at ${origin}. Open PDO at an https:// address, or at http://localhost${port && `:${port}`} on the machine itself.`,
      };
    case "refused":
      return {
        title: "Your browser refuses the microphone to this page",
        text: "Allow it in the browser's settings for this site, by the icon at the left of the address. Then call again.",
      };
    case "missing":
      return { title: "No microphone on this machine", text: "Connect one, or enable it in the sound settings of your system. Then call again." };
    case "busy":
      return { title: "The microphone did not start", text: "Another application may be using it. Close it, then call again." };
  }
}

const LOST: Omit<CallNotice, "room"> = { title: "The call was cut", text: "The connection to PDO was lost. Call again." };

/** PDO answers, and its socket does not open: a proxy, or the core, which takes
 *  the page for another site. */
const BLOCKED: Omit<CallNotice, "room"> = {
  title: "The call did not open",
  text: "PDO answers, but the connection that carries the sound is refused. Open PDO at its Public URL (Settings > General). If you do already, check that the proxy in front of PDO lets WebSockets through.",
};

/** Why I may not join, as Room says it; else PDO did not answer. */
const refusalNotice = (e: unknown): Omit<CallNotice, "room"> =>
  e instanceof ApiError && e.slug !== "internal" ? { title: "You are not in the call", text: e.message } : LOST;

/** What to do when Claude's call could not be ended from here. */
const byHand = (e: unknown) =>
  `${e instanceof TerminalError ? e.message : "Its terminal does not answer."} To end its call, press Ctrl+X then H in its terminal.`;

/** The pieces of one call, from Call to the end. */
interface Line {
  over: AbortController;
  sound: Sound | null;
  socket: ProbedSocket | null;
  /** The command being typed for Claude; it never fails. */
  calling: Promise<void> | null;
  /** Has it erased: Claude is not to come. */
  typing: AbortController;
  /** Once I leave, whether I am the last one: Claude then leaves with me. */
  last: boolean | null;
  /** The frames I sent, those the daemon received, and those I heard. */
  sent: number;
  arrived: number;
  heard: number;
  /** Told each time the call changes. */
  watchers: Set<() => void>;
}

export class RoomCall {
  private state: CallState = { current: null, notice: null };
  private line: Line | null = null;
  private readonly listeners = new Set<() => void>();
  private readonly means: CallMeans;

  constructor(means: CallMeans) {
    this.means = means;
  }

  readonly subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };
  readonly get = () => this.state;

  /** Whether the browser gives its microphone to a page at this address. */
  get isAllowed(): boolean {
    return this.means.media.isAllowed();
  }

  dismissNotice() {
    this.set({ notice: null });
  }

  /** `room` is called again. What went wrong in another one still holds. */
  private forgetNotice(room: string) {
    if (this.state.notice?.room === room) this.dismissNotice();
  }

  /** « Call »: my microphone, then the call of the Room, then Claude. */
  async start({ id, name, project_name, mine, launched_by }: CurrentCall["room"]) {
    if (this.line) return;
    const line: Line = {
      over: new AbortController(),
      sound: null,
      socket: null,
      calling: null,
      typing: new AbortController(),
      last: null,
      sent: 0,
      arrived: 0,
      heard: 0,
      watchers: new Set(),
    };
    this.line = line;
    this.set({
      current: { room: { id, name, project_name, mine, launched_by }, phase: "starting", me: null, myself: null, muted: false, call: null },
    });
    this.forgetNotice(id);
    try {
      const sound = await this.means.media.open(
        (frame) => this.say(line, frame),
        () => void this.leave(line, { title: "The microphone stopped", text: "It was unplugged, or the browser took it back. Call again." }),
        line.over.signal,
      );
      // Hung up while the browser asked.
      if (this.line !== line || line.over.signal.aborted) return sound.close();
      line.sound = sound;
      if (this.state.current?.muted) sound.mute(true);
    } catch (e) {
      return this.finish(line, microphoneNotice(e instanceof MicrophoneError ? e.problem : "busy"));
    }
    let path: string;
    try {
      path = await this.means.socketPath(id);
    } catch (e) {
      return this.finish(line, refusalNotice(e));
    }
    // Hung up meanwhile.
    if (this.line !== line || line.over.signal.aborted) return;
    const socket = this.means.openSocket(path);
    line.socket = socket;
    socket.onMessage((data) => this.receive(line, data));
    socket.onState((state) => {
      if (state === "hors_ligne") void this.cut(line);
    });
  }

  /** The socket closed on its own: it did not open, or the connection is lost. */
  private async cut(line: Line) {
    const current = this.state.current;
    if (this.line !== line || !current) return;
    line.sound?.close();
    if (!current.me) {
      return this.finish(line, await this.means.socketPath(current.room.id).then(() => BLOCKED, refusalNotice));
    }
    if (current.phase === "in" && current.call?.claude !== "ended" && current.call?.participants.length === 1) {
      // The terminal may still answer: Claude does not stay there with nobody.
      this.means.terminal.endCall(current.room.id).catch(() => {});
    }
    this.finish(line, LOST);
  }

  /** Sends what I say. On a slow connection, the call has holes and no delay. */
  private say(line: Line, frame: ArrayBuffer) {
    if (line.sent - line.arrived < AHEAD && line.socket?.send(frame)) line.sent++;
  }

  private receive(line: Line, data: string | ArrayBuffer) {
    if (this.line !== line) return;
    if (typeof data !== "string") {
      if (++line.heard % HEARD === 0) this.tell(line, { type: "heard", frames: line.heard });
      return line.sound?.play(data);
    }
    const message = JSON.parse(data) as { type: string; me: string; call: Call; message: string; frames: number; last: boolean };
    if (message.type === "heard") {
      line.arrived = message.frames;
      return;
    }
    if (message.type === "over") return this.finish(line, { title: "You are not in the call", text: message.message });
    if (message.type === "call_claude") return this.typeCall(line);
    if (message.type === "leaving") {
      line.last = message.last;
      return line.watchers.forEach((look) => look());
    }
    const joined = message.type === "joined";
    const { call } = message;
    const me = joined ? message.me : this.state.current?.me;
    const myself = call.participants.find((p) => p.id === me) ?? this.state.current?.myself ?? null;
    this.change(line, joined ? { phase: "in", me: message.me, myself, call } : { myself, call });
    if (joined && this.state.current?.muted) this.tell(line, { type: "mute", muted: true });
  }

  mute(muted: boolean) {
    const line = this.line;
    if (!line) return;
    line.sound?.mute(muted);
    this.tell(line, { type: "mute", muted });
    this.change(line, { muted });
  }

  /** « Pause Claude »: it hears nobody, for the whole Room. */
  pauseClaude(paused: boolean) {
    if (this.line) this.tell(this.line, { type: "pause", paused });
  }

  /** « Call Claude again »: the daemon then asks one page to, whoever clicked. */
  callClaude() {
    const current = this.state.current;
    if (!this.line || !current) return;
    this.forgetNotice(current.room.id);
    this.tell(this.line, { type: "call_claude" });
  }

  /** The daemon asks this page to start Claude's call. */
  private typeCall(line: Line) {
    const { room } = this.state.current!;
    if (line.calling || line.over.signal.aborted) return this.tell(line, { type: "not_called" });
    line.calling = this.means.terminal
      .startCall(room.id, line.typing.signal)
      .catch((e: unknown) => {
        this.tell(line, { type: "not_called" });
        if (this.line !== line || line.over.signal.aborted) return;
        const text = e instanceof TerminalError ? e.message : "Claude's terminal does not answer.";
        this.set({ notice: { room: room.id, title: "Claude is not in the call", text } });
      })
      .finally(() => (line.calling = null));
  }

  /** « Hang up »: my microphone first, whatever happens to the rest. Done once
   *  the call is over, even when it was being left already. */
  async hangUp() {
    const line = this.line;
    if (!line) return;
    await this.leave(line, null);
    while (this.line === line) await this.until(line, () => false, LEAVES);
  }

  /** « End Claude's call », in a Room everyone left. */
  async endLeftOpen(room: string) {
    this.forgetNotice(room);
    try {
      await this.means.terminal.endCall(room);
      // Time for Claude to leave, and for the page to hear of it.
      await new Promise((done) => setTimeout(done, LEAVES));
    } catch (e) {
      this.set({ notice: { room, title: "Claude's call is still open", text: byHand(e) } });
    }
  }

  /** Leaves, with Claude when nobody stays, then says why, if it was not asked. */
  private async leave(line: Line, why: Omit<CallNotice, "room"> | null) {
    if (this.line !== line || line.over.signal.aborted) return;
    line.sound?.close();
    line.over.abort();
    this.change(line, { phase: "leaving" });
    const stillHere = setInterval(() => this.tell(line, { type: "mute", muted: true }), STILL_HERE);
    let failure: string | null = null;
    try {
      if (await this.isLast(line)) {
        line.typing.abort();
        await this.endClaude(line);
      } else {
        // Called for the others too: the command is typed to its end.
        await line.calling;
      }
    } catch (e) {
      failure = byHand(e);
    } finally {
      clearInterval(stillHere);
    }
    this.finish(line, failure ? { title: "You left the call, Claude did not", text: failure } : why);
  }

  /** Whether nobody stays with Claude. The daemon knows: others may arrive or
   *  leave at the same time. */
  private async isLast(line: Line): Promise<boolean> {
    if (!this.state.current?.me) return false;
    this.tell(line, { type: "leaving" });
    await this.until(line, () => line.last !== null, ANSWERS);
    return line.last ?? this.state.current?.call?.participants.length === 1;
  }

  /** Has Claude leave with me: I am the last one. */
  private async endClaude(line: Line) {
    const room = this.state.current!.room.id;
    await line.calling;
    const claude = () => this.state.current?.call?.claude ?? "ended";
    // Just called, it takes the keys once it is there.
    await this.until(line, () => claude() !== "joining", JOINS);
    for (let attempt = 0; attempt < 2; attempt++) {
      const before = claude();
      if (this.line !== line || before === "ended") return;
      await this.means.terminal.endCall(room);
      if (await this.until(line, () => claude() === "ended", LEAVES)) return;
      if (before === "joining" && claude() === "joining") throw new TerminalError("Claude was still joining, and may do so now.");
    }
    if (this.line === line) throw new TerminalError("Claude is still in the call.");
  }

  /** Whether `test` comes true within `limit` ms, or the call ends. */
  private until(line: Line, test: () => boolean, limit: number): Promise<boolean> {
    return new Promise((resolve) => {
      const look = () => {
        if (this.line === line && !test()) return;
        end(true);
      };
      const end = (found: boolean) => {
        clearTimeout(timer);
        line.watchers.delete(look);
        resolve(found);
      };
      const timer = setTimeout(() => end(false), limit);
      line.watchers.add(look);
      look();
    });
  }

  /** The call is over: nothing of it stays open. */
  private finish(line: Line, notice: Omit<CallNotice, "room"> | null) {
    line.sound?.close();
    line.over.abort();
    line.typing.abort();
    if (this.line !== line) return;
    this.line = null;
    const room = this.state.current!.room.id;
    this.set({ current: null, notice: notice && { room, ...notice } });
    line.socket?.close();
    line.watchers.forEach((look) => look());
  }

  private tell(line: Line, message: object) {
    line.socket?.send(JSON.stringify(message));
  }

  private change(line: Line, change: Partial<CurrentCall>) {
    if (this.line !== line || !this.state.current) return;
    this.set({ current: { ...this.state.current, ...change } });
    line.watchers.forEach((look) => look());
  }

  private set(change: Partial<CallState>) {
    this.state = { ...this.state, ...change };
    this.listeners.forEach((listener) => listener());
  }
}

/** The call of this tab. */
export const roomCall = new RoomCall({
  media: browserMedia,
  terminal: claudeTerminal,
  openSocket: (path) => openProbedSocket(path, { reconnect: false, silenceMs: SILENCE }),
  socketPath: callSocketPath,
});
