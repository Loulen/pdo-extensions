// The call of this tab: its microphone, its socket and its sound. It lives here,
// outside every component, so that what shows it (the page, a bar on the other
// screens) may come and go. One call at a time.
import { openProbedSocket, type ProbedSocket } from "@pdo/extension-ui";
import { callPath, type Call, type Room } from "../api";
import { MicrophoneError, browserMedia, type Media, type MicrophoneProblem, type Sound } from "./media";
import { TerminalError, claudeTerminal, type ClaudeTerminal } from "./terminal";

/** What the call goes through; a test gives fake ones. */
export interface CallMeans {
  media: Media;
  terminal: ClaudeTerminal;
  openSocket: (path: string) => ProbedSocket;
}

/** The daemon says something every two seconds: silent longer, it is gone. */
const SILENCE = 6000;

/** How long Claude may take to leave once told, and to be there once called, in ms. */
const LEAVES = 2500;
const JOINS = 4000;

export interface CurrentCall {
  room: Pick<Room, "id" | "name" | "project_name">;
  /** `leaving`: the microphone is off, Claude is being told. */
  phase: "starting" | "in" | "leaving";
  /** My id among the Participants, once I am one. */
  me: string | null;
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

/** The pieces of one call, from Call to the end. */
interface Line {
  over: AbortController;
  sound: Sound | null;
  socket: ProbedSocket | null;
  /** The command being typed for Claude; it never fails. */
  calling: Promise<void> | null;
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

  /** « Call »: my microphone, then the call of the Room, then Claude. */
  async start({ id, name, project_name }: CurrentCall["room"]) {
    if (this.line) return;
    const line: Line = { over: new AbortController(), sound: null, socket: null, calling: null, watchers: new Set() };
    this.line = line;
    this.set({ current: { room: { id, name, project_name }, phase: "starting", me: null, muted: false, call: null }, notice: null });
    try {
      const sound = await this.means.media.open(
        (frame) => line.socket?.send(frame),
        () => this.finish(line, { title: "The microphone stopped", text: "It was unplugged, or the browser took it back. Call again." }),
      );
      // Hung up while the browser asked.
      if (this.line !== line || line.over.signal.aborted) return sound.close();
      line.sound = sound;
    } catch (e) {
      return this.finish(line, microphoneNotice(e instanceof MicrophoneError ? e.problem : "busy"));
    }
    const socket = this.means.openSocket(callPath(id));
    line.socket = socket;
    socket.onMessage((data) => this.receive(line, data));
    socket.onState((state) => {
      if (state === "hors_ligne") this.finish(line, { title: "The call was cut", text: "The connection to PDO was lost. Call again." });
    });
  }

  private receive(line: Line, data: string | ArrayBuffer) {
    if (this.line !== line) return;
    if (typeof data !== "string") return line.sound?.play(data);
    const message = JSON.parse(data) as { type: string; me: string; call: Call; message: string };
    if (message.type === "over") return this.finish(line, { title: "You are not in the call", text: message.message });
    const joined = message.type === "joined";
    this.change(line, joined ? { phase: "in", me: message.me, call: message.call } : { call: message.call });
    if (joined && this.state.current?.muted) this.tell(line, { type: "mute", muted: true });
    // Otherwise it was left in the call, by who closed their tab.
    if (joined && message.call.claude === "joining") this.callClaude();
  }

  mute(muted: boolean) {
    const line = this.line;
    if (!line) return;
    line.sound?.mute(muted);
    this.tell(line, { type: "mute", muted });
    this.change(line, { muted });
  }

  /** « Call Claude again », and the first time. */
  callClaude() {
    const line = this.line;
    const current = this.state.current;
    if (!line || !current || line.calling || line.over.signal.aborted) return;
    this.set({ notice: null });
    this.tell(line, { type: "calling" });
    line.calling = this.means.terminal
      .startCall(current.room.id, line.over.signal)
      .catch((e: unknown) => {
        this.tell(line, { type: "not_called" });
        if (this.line !== line || line.over.signal.aborted) return;
        const text = e instanceof TerminalError ? e.message : "Claude's terminal does not answer.";
        this.set({ notice: { room: current.room.id, title: "Claude is not in the call", text } });
      })
      .finally(() => (line.calling = null));
  }

  /** « Hang up »: my microphone first, whatever happens to the rest. */
  async hangUp() {
    const line = this.line;
    if (!line || line.over.signal.aborted) return;
    line.sound?.close();
    line.over.abort();
    this.change(line, { phase: "leaving" });
    let failure: string | null = null;
    try {
      await this.endClaude(line);
    } catch (e) {
      const why = e instanceof TerminalError ? e.message : "Its terminal does not answer.";
      failure = `${why} To end its call, press Ctrl+X then H in its terminal.`;
    }
    this.finish(line, failure ? { title: "You left the call, Claude did not", text: failure } : null);
  }

  /** Has Claude leave with me: I am alone. */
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
      // Called in vain: there is no call to end.
      if (before === "joining" && claude() === "joining") return;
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
});
