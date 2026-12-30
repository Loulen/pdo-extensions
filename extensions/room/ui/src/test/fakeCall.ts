// A call without microphone, terminal nor daemon: a test speaks for the browser
// and for the daemon, and reads what was asked of each.
import { RoomCall } from "../call/call";
import { MicrophoneError, type Media, type MicrophoneProblem } from "../call/media";
import { TerminalError, type ClaudeTerminal } from "../call/terminal";
import type { Call, Participant, Person } from "../api";
import { FakeSocket } from "./fakeSocket";

export const ME: Participant = {
  id: "7",
  actor: { kind: "identified", namespace: "iam", id: "alice" },
  name: "Alice Martin",
  avatar_url: null,
  muted: false,
  talking: false,
};

export const BOB: Participant = {
  ...ME,
  id: "8",
  actor: { kind: "identified", namespace: "iam", id: "bob" },
  name: "Bob Leroy",
};

export class FakeMedia implements Media {
  allowed = true;
  problem: MicrophoneProblem | null = null;
  /** The microphone in use, if any. */
  live: { said: (frame: ArrayBuffer) => void; lost: () => void; muted: boolean } | null = null;
  played: ArrayBuffer[] = [];

  isAllowed = () => this.allowed;
  /** What the browser waits for, as the answer of the person. */
  asked: Promise<void> = Promise.resolve();
  open = async (said: (frame: ArrayBuffer) => void, lost: () => void) => {
    await this.asked;
    if (this.problem) throw new MicrophoneError(this.problem);
    const live = { said, lost, muted: false };
    this.live = live;
    return {
      play: (frame: ArrayBuffer) => void this.played.push(frame),
      mute: (muted: boolean) => void (live.muted = muted),
      close: () => void (this.live = null),
    };
  };
}

export class FakeTerminal implements ClaudeTerminal {
  /** What was done in Claude's terminal, and whether the microphone was open then. */
  done: string[] = [];
  failure: string | null = null;
  private readonly media: FakeMedia;
  constructor(media: FakeMedia) {
    this.media = media;
  }
  private act(what: string) {
    this.done.push(`${what}${this.media.live ? "" : ", microphone off"}`);
    if (this.failure) throw new TerminalError(this.failure);
  }
  startCall = async (session: string) => this.act(`call ${session}`);
  endCall = async (session: string) => this.act(`hang up ${session}`);
}

export function fakeCall() {
  const media = new FakeMedia();
  const terminal = new FakeTerminal(media);
  const sockets: FakeSocket[] = [];
  /** What Room, or the network, answers instead of the path of the socket. */
  const refusal: { error: Error | null } = { error: null };
  const call = new RoomCall({
    media,
    terminal,
    openSocket: (path) => {
      const socket = new FakeSocket(path);
      sockets.push(socket);
      return socket;
    },
    socketPath: async (room) => {
      if (refusal.error) throw refusal.error;
      return `/call/${room}`;
    },
  });
  const say = (message: object) => sockets.at(-1)!.deliver(message);
  /** The others in the call, and who put Claude on pause. */
  const around: { others: Participant[]; paused_by: Person | null } = { others: [], paused_by: null };
  const told = (claude: Call["claude"], me: Partial<Participant>[]): Call => ({
    claude,
    paused_by: around.paused_by,
    participants: [...around.others, ...me.map((change) => ({ ...ME, ...change }))],
  });
  return {
    around,
    call,
    media,
    terminal,
    sockets,
    refusal,
    /** The daemon lets me in; first, I am asked to call Claude. */
    join: (claude: Call["claude"] = "joining") => {
      const socket = sockets.at(-1)!;
      socket.onText = ({ type }) => type === "leaving" && say({ type, last: around.others.length === 0 && claude !== "ended" });
      socket.to("ouvert");
      say({ type: "joined", me: ME.id, call: told(claude, [{}]) });
      if (claude === "joining" && around.others.length === 0) say({ type: "call_claude" });
    },
    /** The daemon says where the call stands. */
    tell: (claude: Call["claude"], me: Partial<Participant> = {}) => say({ type: "call", call: told(claude, [me]) }),
    /** The same, once I said that I leave. */
    tellWithoutMe: (claude: Call["claude"]) => say({ type: "call", call: told(claude, []) }),
    say,
    over: (message: string) => say({ type: "over", message }),
  };
}
