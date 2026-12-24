// The microphone and the sound of this browser, for a call.
import worklet from "./worklet.js?raw";

/** Why the browser gives no microphone. */
export type MicrophoneProblem = "insecure" | "refused" | "missing" | "busy";

export class MicrophoneError extends Error {
  readonly problem: MicrophoneProblem;
  constructor(problem: MicrophoneProblem) {
    super(problem);
    this.problem = problem;
  }
}

/** The microphone and the speaker of this browser, open. */
export interface Sound {
  /** Plays a frame of the call. */
  play(frame: ArrayBuffer): void;
  mute(muted: boolean): void;
  /** Gives the microphone back at once. */
  close(): void;
}

export interface Media {
  /** Whether a page opened at this address may use a microphone at all. */
  isAllowed(): boolean;
  /** Opens both: `said` receives each frame of the microphone, `lost` is told
   *  when the browser takes it back. Throws a `MicrophoneError`. Once `over` is
   *  aborted, the microphone is given back, even while it opens. */
  open(said: (frame: ArrayBuffer) => void, lost: () => void, over: AbortSignal): Promise<Sound>;
}

function problemOf(error: unknown): MicrophoneProblem {
  switch (error instanceof Error || error instanceof DOMException ? error.name : "") {
    case "NotFoundError":
    case "OverconstrainedError":
      return "missing";
    case "NotAllowedError":
    case "SecurityError":
      return "refused";
    default:
      return "busy";
  }
}

export const browserMedia: Media = {
  // A browser hides its microphone from a page without HTTPS, but on localhost.
  isAllowed: () => window.isSecureContext && !!navigator.mediaDevices,

  async open(said, lost, over) {
    if (!this.isAllowed()) throw new MicrophoneError("insecure");
    const microphone = await navigator.mediaDevices
      .getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } })
      .catch((e: unknown) => {
        throw new MicrophoneError(problemOf(e));
      });
    const tracks = microphone.getAudioTracks();
    // At the rate of the machine: a browser may refuse to mix two.
    const context = new AudioContext({ latencyHint: "interactive" });
    const close = () => {
      over.removeEventListener("abort", close);
      for (const track of tracks) {
        track.onended = null;
        track.stop();
      }
      void context.close().catch(() => {});
    };
    for (const track of tracks) track.onended = lost;
    over.addEventListener("abort", close);
    if (over.aborted) close();
    try {
      const code = URL.createObjectURL(new Blob([worklet], { type: "text/javascript" }));
      await context.audioWorklet.addModule(code).finally(() => URL.revokeObjectURL(code));
      const input = new AudioWorkletNode(context, "room-microphone", { numberOfOutputs: 0 });
      input.port.onmessage = ({ data }: MessageEvent<ArrayBuffer>) => said(data);
      context.createMediaStreamSource(microphone).connect(input);
      const output = new AudioWorkletNode(context, "room-speaker", { numberOfInputs: 0 });
      output.connect(context.destination);
      await context.resume();
      return {
        play: (frame) => output.port.postMessage(frame, [frame]),
        // The browser then sends silence: the frames go on, and say the page is there.
        mute: (muted) => tracks.forEach((track) => (track.enabled = !muted)),
        close,
      };
    } catch (e) {
      close();
      throw e;
    }
  },
};
