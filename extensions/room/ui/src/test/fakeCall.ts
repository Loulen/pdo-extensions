// A call without microphone, terminal nor daemon: a test speaks for the browser
// and for the daemon, and reads what was asked of each.
import { RoomCall } from "../call/call";
import { MicrophoneError, type Media, type MicrophoneProblem } from "../call/media";
import { TerminalError, type ClaudeTerminal } from "../call/terminal";
import type { Call, Participant } from "../api";
import { FakeSocket } from "./fakeSocket";

export const ME: Participant = {
  id: "7",
  actor: { kind: "identified", namespace: "iam", id: "alice" },
  name: "Alice Martin",
  avatar_url: null,
  muted: false,
  talking: false,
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
  return {
    call,
    media,
    terminal,
    sockets,
    refusal,
    /** The daemon lets me in. */
    join: (claude: Call["claude"] = "joining") => {
      sockets.at(-1)!.to("ouvert");
      say({ type: "joined", me: ME.id, call: { claude, participants: [ME] } });
    },
    /** The daemon says where the call stands. */
    tell: (claude: Call["claude"], me: Partial<Participant> = {}) => say({ type: "call", call: { claude, participants: [{ ...ME, ...me }] } }),
    over: (message: string) => say({ type: "over", message }),
  };
}
