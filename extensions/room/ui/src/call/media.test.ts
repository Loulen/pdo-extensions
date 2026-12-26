import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MicrophoneError, browserMedia } from "./media";

/** What a browser gives: its microphone, then the engine that carries its sound. */
const track = { enabled: true, stop: vi.fn(), onended: null as (() => void) | null };
const getUserMedia = vi.fn();
let resume: () => Promise<void>;
const nodes: Record<string, { port: { postMessage: ReturnType<typeof vi.fn>; onmessage: ((e: object) => void) | null } }> = {};
const closed = vi.fn(async () => {});

beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(track, { enabled: true, onended: null });
  getUserMedia.mockResolvedValue({ getAudioTracks: () => [track] });
  resume = async () => {};
  vi.stubGlobal("isSecureContext", true);
  vi.stubGlobal("navigator", { mediaDevices: { getUserMedia } });
  vi.stubGlobal("URL", { createObjectURL: () => "blob:worklet", revokeObjectURL: () => {} });
  vi.stubGlobal(
    "AudioContext",
    class {
      audioWorklet = { addModule: async () => {} };
      createMediaStreamSource = () => ({ connect: () => {} });
      resume = () => resume();
      close = closed;
    },
  );
  vi.stubGlobal(
    "AudioWorkletNode",
    class {
      port = { postMessage: vi.fn(), onmessage: null };
      connect = () => {};
      constructor(_: unknown, name: string) {
        nodes[name] = this;
      }
    },
  );
});
afterEach(() => vi.unstubAllGlobals());

const never = () => new AbortController().signal;

describe("the microphone of the browser", () => {
  it("carries what I say and what I hear, and stops for good", async () => {
    const said = vi.fn();
    const lost = vi.fn();
    const sound = await browserMedia.open(said, lost, never());
    const frame = new ArrayBuffer(2);
    nodes["room-microphone"].port.onmessage!({ data: frame });
    expect(said).toHaveBeenCalledWith(frame);
    sound.play(frame);
    expect(nodes["room-speaker"].port.postMessage).toHaveBeenCalledWith(frame, [frame]);
    sound.mute(true);
    expect(track.enabled).toBe(false);
    sound.mute(false);
    expect(track.enabled).toBe(true);
    track.onended!();
    expect(lost).toHaveBeenCalledOnce();
    sound.close();
    expect(track.stop).toHaveBeenCalled();
    expect(track.onended).toBeNull();
    expect(closed).toHaveBeenCalled();
  });

  it("is given back at once, even while the sound starts", async () => {
    resume = () => new Promise(() => {});
    const over = new AbortController();
    void browserMedia.open(vi.fn(), vi.fn(), over.signal);
    await vi.waitFor(() => expect(nodes["room-speaker"]).toBeDefined());
    await vi.waitFor(() => expect(track.onended).not.toBeNull());
    expect(track.stop).not.toHaveBeenCalled();
    over.abort();
    expect(track.stop).toHaveBeenCalled();
  });

  it("is given back when I hung up before the browser gave it", async () => {
    const over = new AbortController();
    over.abort();
    await browserMedia.open(vi.fn(), vi.fn(), over.signal);
    expect(track.stop).toHaveBeenCalled();
  });

  it("is given back when the sound does not start", async () => {
    resume = () => Promise.reject(new Error("no output"));
    await expect(browserMedia.open(vi.fn(), vi.fn(), never())).rejects.toThrow("no output");
    expect(track.stop).toHaveBeenCalled();
  });

  it.each([
    ["NotAllowedError", "refused"],
    ["NotFoundError", "missing"],
    ["NotReadableError", "busy"],
  ])("says what %s means", async (name, problem) => {
    getUserMedia.mockRejectedValue(new DOMException("", name));
    const error = await browserMedia.open(vi.fn(), vi.fn(), never()).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(MicrophoneError);
    expect((error as MicrophoneError).problem).toBe(problem);
  });

  it("is not asked for on a page without HTTPS", async () => {
    vi.stubGlobal("isSecureContext", false);
    expect(browserMedia.isAllowed()).toBe(false);
    await expect(browserMedia.open(vi.fn(), vi.fn(), never())).rejects.toMatchObject({ problem: "insecure" });
    expect(getUserMedia).not.toHaveBeenCalled();
  });
});
